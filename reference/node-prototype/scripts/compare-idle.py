#!/usr/bin/env python3
"""Linux上の空ランチャーだけを比較する。実機・操作互換・採用判定の代替にはしない。"""
import argparse
import datetime
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time
import threading
import queue
import signal
import hashlib
from smoke import ROOT, cleanup, first_line, wait_gone

HZ=os.sysconf('SC_CLK_TCK')
PAGE=os.sysconf('SC_PAGE_SIZE')


def proc_stat(text):
    """commに空白や括弧が含まれても、CPU時間と親PIDをずらさない。"""
    name,fields=text.rsplit(') ',1)
    fields=fields.split()
    return {'name':name.split(' (',1)[1], 'state':fields[0], 'parent':int(fields[1]),
            'start_ticks':int(fields[19]),
            'cpu_s':(int(fields[11])+int(fields[12]))/HZ, 'rss_mib':int(fields[21])*PAGE/1048576}


def snapshot(parent):
    """直接のプロセスツリーを数える。共有portal等は対象外として記録する。"""
    table={}
    for directory in Path('/proc').iterdir():
        if not directory.name.isdigit():
            continue
        try:
            table[int(directory.name)]=proc_stat((directory/'stat').read_text())
        except (OSError,ValueError,IndexError):
            continue
    selected={parent}
    while True:
        descendants={pid for pid,entry in table.items() if entry['parent'] in selected}
        if descendants<=selected:
            break
        selected|=descendants
    result={}
    for pid in sorted(selected):
        if pid not in table or table[pid]['state']=='Z':
            continue
        item=table[pid]
        try:
            rollup=Path(f'/proc/{pid}/smaps_rollup').read_text()
            memory={line.split(':',1)[0]:float(line.split()[1])/1024
                    for line in rollup.splitlines() if line.startswith(('Rss:','Pss:'))}
            item['rss_mib']=memory['Rss']
            item['pss_mib']=memory['Pss']
        except (OSError,ValueError,KeyError):
            # 読めないsandboxプロセスをゼロ扱いすると、少なく見える結果を作ってしまう。
            item['pss_mib']=None
        result[str(pid)]=item
    if str(parent) not in result:
        raise RuntimeError('application exited during measurement')
    return {'t':time.monotonic(),'processes':result,'load':os.getloadavg()}


def summarize(samples):
    """欠測のPSSと、プロセス出入りで欠けるCPU時間は比較可能な値にしない。"""
    pss=[]
    rss=[]
    for sample in samples:
        entries=list(sample['processes'].values())
        rss.append(sum(entry['rss_mib'] for entry in entries))
        pss.append(None if any(entry['pss_mib'] is None for entry in entries)
                   else sum(entry['pss_mib'] for entry in entries))
    identities=lambda sample:{(pid,item.get('start_ticks')) for pid,item in sample['processes'].items()}
    stable=all(identities(sample)==identities(samples[0]) for sample in samples)
    cpu=None
    if stable:
        before=sum(item['cpu_s'] for item in samples[0]['processes'].values())
        after=sum(item['cpu_s'] for item in samples[-1]['processes'].values())
        cpu=100*(after-before)/(samples[-1]['t']-samples[0]['t'])
    return {'rss_sum_mib_median':statistics.median(rss),
            'pss_sum_mib_median':None if None in pss else statistics.median(pss),
            'cpu_pct_one_core':cpu,'stable_processes':stable,
            'process_count':len(samples[-1]['processes'])}


def electron_app(source,root):
    """main/preloadだけを一時環境へ複写し、利用者設定は参照しない。"""
    app=root/'app'
    (app/'electron').mkdir(parents=True)
    for name in ['main.cjs','preload.cjs']:
        shutil.copy2(source/'electron'/name,app/'electron'/name)
    if (source/'electron/build/icon.png').is_file():
        (app/'electron/build').mkdir()
        shutil.copy2(source/'electron/build/icon.png',app/'electron/build/icon.png')
    # main.jsの直接実行判定はargvとimport.meta.urlの一致を見る。
    # symlink経由だとNodeのrealpath解決と食い違うため、公開済みdistだけを実体複写する。
    shutil.copytree(source/'packages/server/dist',app/'packages/server/dist')
    shutil.copy2(source/'packages/server/package.json',app/'packages/server/package.json')
    (app/'packages/web-ui').mkdir()
    (app/'packages/web-ui/dist').symlink_to(source/'packages/web-ui/dist',target_is_directory=True)
    (app/'node_modules').symlink_to(source/'node_modules',target_is_directory=True)
    wrapper=app/'electron/benchmark.cjs'
    wrapper.write_text(r'''
const {app}=require('electron');
const path=require('node:path');
app.setPath('userData',path.join(__dirname,'../../electron-data'));
process.stdin.on('end',()=>app.quit());process.stdin.resume();
app.on('browser-window-created',(_,window)=>{
  let reported=false;
  window.webContents.on('did-finish-load',()=>{
    if(!window.webContents.getURL().startsWith('http://127.0.0.1:')){
      window.webContents.executeJavaScript("document.body.innerText.includes('起動できませんでした')")
        .then(failed=>{if(failed)process.stdout.write(JSON.stringify({event:'application-error'})+'\n');});
      return;
    }
    const poll=async()=>{
      if(reported||window.isDestroyed())return;
      const ok=await window.webContents.executeJavaScript("Boolean(document.querySelector('.launcher'))");
      if(ok){reported=true;process.stdout.write(JSON.stringify({event:'webview-ready'})+'\n');}
      else setTimeout(poll,100);
    };poll().catch(()=>process.exit(1));
  });
});
require('./main.cjs');
''')
    return wrapper


def remember(owned,sample):
    """計測前からPIDと生成時刻を保持し、失敗時にも別プロセスを止めない。"""
    for pid,entry in sample['processes'].items():
        owned[int(pid)]=entry['start_ticks']


def cleanup_owned(owned):
    """生成時刻が一致する自分の子孫だけを回収し、次のtrialへ残さない。"""
    def running(pid,start):
        try:
            entry=proc_stat(Path(f'/proc/{pid}/stat').read_text())
            return entry['start_ticks']==start and entry['state']!='Z'
        except (OSError,ValueError,IndexError):
            return False
    for action in [signal.SIGTERM,signal.SIGKILL]:
        for pid,start in owned.items():
            if running(pid,start):
                try: os.kill(pid,action)
                except ProcessLookupError: pass
        deadline=time.monotonic()+2
        while time.monotonic()<deadline:
            if not any(running(pid,start) for pid,start in owned.items()): return
            time.sleep(.025)
    if any(running(pid,start) for pid,start in owned.items()):
        raise RuntimeError('owned application process remains')


def cleanup_group(group):
    """最初の観測前に親が落ちても、専用group内の子を回収する。"""
    for action in [signal.SIGTERM,signal.SIGKILL]:
        try: os.killpg(group,action)
        except ProcessLookupError: return
        # zombieはowned側でも実行中と数えない。groupの回収はinitへ委譲される。
        time.sleep(.05)


def trial(kind,source,electron,duration,tauri=None,settle=3):
    """起動・描画を確認してから静止し、同じ観測窓で複数回採取する。"""
    with tempfile.TemporaryDirectory(prefix=f'ts5250-idle-{kind}-') as temporary:
        root=Path(temporary)
        env={key:os.environ[key] for key in ['PATH','HOME','DISPLAY','WAYLAND_DISPLAY','XDG_RUNTIME_DIR',
                                              'DBUS_SESSION_BUS_ADDRESS','LANG','XAUTHORITY'] if key in os.environ}
        env['TS5250_NODE_PATH']=shutil.which('node') or 'node'
        if kind=='electron':
            command=[str(electron),str(electron_app(source,root))]
        else:
            command=[str(tauri or ROOT/'target/debug/ts5250-desktop'),'--source-root',str(source),
                     '--data-dir',str(root/'data'),'--smoke-test']
        with (root/'stderr.log').open('w') as stderr:
            started=time.monotonic()
            process=subprocess.Popen(command,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                                     stderr=stderr,text=True,start_new_session=True)
            owned={}
            try:
                lines=queue.Queue()
                def read_lines():
                    for line in process.stdout: lines.put(line)
                    lines.put('')
                threading.Thread(target=read_lines,daemon=True).start()
                deadline=time.monotonic()+25
                while time.monotonic()<deadline:
                    remember(owned,snapshot(process.pid))
                    try: line=lines.get(timeout=.1)
                    except queue.Empty: continue
                    if not line:
                        # stderrには新規生成の秘密が出る可能性もあるため、本文を転記しない。
                        raise RuntimeError(kind+' exited before native launcher became ready')
                    try:
                        event=json.loads(line)
                    except json.JSONDecodeError:
                        continue
                    if event.get('event')=='application-error':
                        raise RuntimeError(kind+' showed a startup failure')
                    if event.get('event')=='webview-ready':
                        break
                else:
                    raise RuntimeError(kind+' timed out before launcher became ready')
                startup=time.monotonic()-started
                time.sleep(settle)
                samples=[snapshot(process.pid)]
                remember(owned,samples[-1])
                while samples[-1]['t']-samples[0]['t']<duration:
                    time.sleep(.25)
                    samples.append(snapshot(process.pid))
                    remember(owned,samples[-1])
                descendants=[int(pid) for pid in samples[-1]['processes'] if int(pid)!=process.pid]
                if kind=='electron':
                    process.stdin.close()
                else:
                    process.terminate()
                    process.stdin.close()
                if process.wait(timeout=8)!=0:
                    raise RuntimeError(kind+' exited abnormally; trial is invalid')
                for pid in descendants:
                    wait_gone(pid)
                return {'kind':kind,'startup_s':startup,'summary':summarize(samples),'samples':samples}
            finally:
                if process.poll() is None:
                    try: remember(owned,snapshot(process.pid))
                    except RuntimeError: pass
                # Electronの正常終了はwrapperの寿命pipeを使い、before-quitを通す。
                if kind=='electron' and not process.stdin.closed: process.stdin.close()
                if process.poll() is None:
                    if kind!='electron': process.terminate()
                    try: process.wait(timeout=5)
                    except subprocess.TimeoutExpired: process.kill();process.wait(timeout=5)
                if not process.stdin.closed: process.stdin.close()
                cleanup_group(process.pid)
                cleanup_owned(owned)
                process.stdout.close()


def main():
    if not os.sys.platform.startswith('linux'):
        raise SystemExit('Linux専用の予備計測です')
    parser=argparse.ArgumentParser()
    parser.add_argument('--electron',type=Path,required=True)
    parser.add_argument('--source-root',type=Path,default=ROOT.parents[2]/'ts5250')
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--seconds',type=float,default=10)
    parser.add_argument('--tauri',type=Path,default=ROOT/'target/debug/ts5250-desktop')
    args=parser.parse_args()
    if not 3<=args.seconds<=120:
        parser.error('--seconds must be 3..120')
    source=args.source_root.resolve()
    version=json.loads((source/'electron/package-lock.json').read_text())['packages']['node_modules/electron']['version']
    actual=subprocess.check_output([str(args.electron.resolve()),'--version'],text=True).strip()
    if actual!='v'+version:
        raise SystemExit('Electron runtime does not match the source lockfile')
    result={'at_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),
            'source_commit':subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip(),
            'electron':actual,'node':subprocess.check_output(['node','--version'],text=True).strip(),
            'tauri_build':'release opt-level=3 debug=0' if args.tauri.parent.name=='release' else 'dev opt-level=0 debug=0',
            'tauri_binary_sha256':hashlib.sha256(args.tauri.read_bytes()).hexdigest(),
            'scope':'blank launcher only; direct process tree; shared portal/DBus/compositor and external GPU memory excluded; no host connection',
            'differences':['Electron default startup creates a fresh master key; Rust comparison startup does not',
                           'Blank startup only; not a production adoption decision'],
            'runs':[]}
    for kind in ['electron','tauri','tauri','electron']:
        record=trial(kind,source,args.electron.resolve(),args.seconds,tauri=args.tauri.resolve())
        result['runs'].append(record)
        args.output.parent.mkdir(parents=True,exist_ok=True)
        args.output.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
        print(json.dumps({'kind':kind,**record['summary']},ensure_ascii=False),flush=True)


if __name__=='__main__':
    main()
