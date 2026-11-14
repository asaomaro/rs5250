import os,json,subprocess,time,urllib.request,pathlib,statistics,signal
root='/workspaces/ts5250'
out=pathlib.Path('/tmp/ts5250-resource-check')
(out/'profiles.json').write_text('{"systems":[],"sessions":[]}')
hz=os.sysconf('SC_CLK_TCK')
def sample(pid):
    stat=pathlib.Path(f'/proc/{pid}/stat').read_text().split()
    mem={}
    for line in pathlib.Path(f'/proc/{pid}/smaps_rollup').read_text().splitlines():
        a=line.split()
        if a[0] in ['Rss:','Pss:','Private_Clean:','Private_Dirty:']: mem[a[0][:-1]]=int(a[1])/1024
    return {'t':time.monotonic(),'cpu_s':(int(stat[13])+int(stat[14]))/hz,**mem}
results=[]
for kind in ['node-only','server']:
  for run in [1,2]:
    args=['node','-e','setInterval(()=>{},60000)'] if kind=='node-only' else ['node',root+'/packages/server/dist/main.js','--http','13459','--host','127.0.0.1','--profiles',str(out/'profiles.json'),'--connections',str(out/'connections.json'),'--macros',str(out/'macros.json'),'--web-root',root+'/packages/web-ui/dist']
    with (out/f'{kind}-{run}.log').open('w') as log:
      start=time.monotonic()
      p=subprocess.Popen(args,cwd=out,stdout=log,stderr=log)
      try:
        if kind=='server':
          while True:
            if p.poll() is not None: raise RuntimeError('server exited; see log')
            try:
              with urllib.request.urlopen('http://127.0.0.1:13459/healthz',timeout=.2) as r: health=json.load(r)
              break
            except Exception:
              if time.monotonic()-start>15: raise
              time.sleep(.02)
          ready=time.monotonic()-start
          with urllib.request.urlopen('http://127.0.0.1:13459/',timeout=5) as r: assert r.status==200; r.read()
        else: ready=None
        time.sleep(3)
        samples=[sample(p.pid)]
        for i in range(50):
          time.sleep(.2)
          samples.append(sample(p.pid))
        a,b=samples[0],samples[-1]
        result={'kind':kind,'run':run,'ready_s':ready,'rss_MiB_min':min(s['Rss'] for s in samples),'rss_MiB_max':max(s['Rss'] for s in samples),'pss_MiB_last':b['Pss'],'private_MiB_last':b['Private_Clean']+b['Private_Dirty'],'idle_cpu_pct_one_core':100*(b['cpu_s']-a['cpu_s'])/(b['t']-a['t']),'sample_seconds':b['t']-a['t'],'total_cpu_s':b['cpu_s']}
        results.append(result)
        (out/'results.json').write_text(json.dumps(results,indent=2))
        print(json.dumps(result),flush=True)
      finally:
        p.terminate()
        try:p.wait(timeout=5)
        except subprocess.TimeoutExpired:p.kill();p.wait()
