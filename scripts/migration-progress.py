#!/usr/bin/env python3
"""Recompute rs5250 acceptance from evidence-backed, fixed rational weights."""
import argparse
import hashlib
import json
import re
import sys
from fractions import Fraction
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
DEFAULT = ROOT / 'docs/migration/progress.json'
REPORT = ROOT / 'docs/migration/progress.md'
CATEGORY_IDS = {f'T{i}' for i in range(1, 15)}
DEFINITION = ('id', 'origin', 'title', 'environment', 'acceptance', 'weight')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f'duplicate JSON key: {key}')
        result[key] = value
    return result


def load(path):
    return json.loads(Path(path).read_text(encoding='utf-8'), object_pairs_hook=unique_keys)


def nonempty(value):
    return isinstance(value, str) and bool(value.strip())


def repo_path(value):
    require(nonempty(value), 'empty repository path')
    path = Path(value)
    require(not path.is_absolute() and '..' not in path.parts, f'unsafe evidence path: {value}')
    resolved = (ROOT / path).resolve()
    require(resolved.is_relative_to(ROOT) and resolved.exists(), f'missing evidence: {value}')
    return resolved


def weight(value):
    require(isinstance(value, str) and re.fullmatch(r'[1-9][0-9]*/[1-9][0-9]*', value),
            f'expected positive rational weight: {value}')
    number = Fraction(value)
    require(value == f'{number.numerator}/{number.denominator}', f'unreduced weight: {value}')
    return number


def keyed(items, label):
    require(isinstance(items, list) and bool(items), f'{label}: expected nonempty list')
    result = {}
    for item in items:
        require(isinstance(item, dict) and nonempty(item.get('id')), f'{label}: missing id')
        require(item['id'] not in result, f'{label}: duplicate id {item["id"]}')
        result[item['id']] = item
    return result


def validate(data, check_evidence_files=True):
    require(data['schema_version'] == 1 and type(data['schema_version']) is int, 'unsupported schema')
    require(nonempty(data['baseline']['version']) and nonempty(data['baseline']['reason']), 'missing baseline')
    require(re.fullmatch(r'\d{4}-\d{2}-\d{2}', data['as_of']), 'invalid as_of')
    require(re.fullmatch(r'[0-9a-f]{40}', data['source_revision']), 'missing exact source revision')
    basis_path = repo_path(data['basis'])
    require(data['basis_sha256'] == hashlib.sha256(basis_path.read_bytes()).hexdigest(), 'fixed basis fingerprint changed')
    basis = load(basis_path)
    require(basis['schema_version'] == 1 and nonempty(basis['scope_version']), 'invalid basis')
    categories = keyed(data['categories'], 'categories')
    origins = keyed(basis['categories'], 'basis categories')
    require(categories.keys() == origins.keys() == CATEGORY_IDS, 'must retain T1 through T14')
    parent = (ROOT / '.aidev/works/20261114-rust-webview-migration/tasks.md').read_text()
    require(set(re.findall(r'^- \[[ x]\] (T\d+):', parent, re.M)) == CATEGORY_IDS, 'parent classification drift')
    route_ids = set()
    scores = {}
    for cid, category in categories.items():
        frozen = origins[cid]
        require(category['weight'] == '1/1', f'{cid}: category weight must be 1/1')
        require(category['title'] == frozen['title'] and category['allocation'] == frozen['allocation'],
                f'{cid}: changed category definition')
        require(repo_path(category['source']).is_file(), 'category source must be a file')
        original = keyed(frozen['origins'], 'origins')
        require(sum((weight(m['weight']) for m in original.values()), Fraction()) == 1, 'invalid basis sum')
        allocated = {oid: Fraction() for oid in original}
        score = Fraction()
        routes = keyed(category['routes'], 'routes')
        for rid, route in routes.items():
            require(rid.startswith(cid + '.') and rid not in route_ids, f'invalid or repeated route id: {rid}')
            route_ids.add(rid)
            for key in ('title', 'environment', 'acceptance', 'note'):
                require(nonempty(route[key]), f'{rid}: missing {key}')
            oid = route['origin']
            require(oid in original, f'{rid}: unknown original weight')
            value = weight(route['weight'])
            allocated[oid] += value
            # An unsplit initial route retains its reviewed acceptance definition.
            if rid == oid:
                require(all(route[k] == original[oid][k] for k in ('title', 'environment', 'acceptance', 'weight')),
                        f'{rid}: initial definition changed')
            require(route['status'] in ('accepted', 'remaining'), f'{rid}: invalid status')
            evidence = route['evidence']
            require(isinstance(evidence, dict), f'{rid}: invalid evidence object')
            require(set(evidence) <= {'implementation', 'integration', 'review'}, f'{rid}: unknown evidence role')
            for role, paths in evidence.items():
                require(isinstance(paths, list) and bool(paths), f'{rid}: empty {role}')
                for path in paths:
                    if check_evidence_files:
                        repo_path(path)
                    else:
                        require(nonempty(path) and not Path(path).is_absolute() and '..' not in Path(path).parts,
                                f'unsafe evidence path: {path}')
            if route['status'] == 'accepted':
                require(route['remaining_kind'] is None, f'{rid}: accepted route has remaining reason')
                require(set(evidence) == {'implementation', 'integration', 'review'}, f'{rid}: incomplete acceptance evidence')
                score += value
            else:
                require(route['remaining_kind'] in ('unimplemented', 'unverified', 'unknown_scope'),
                        f'{rid}: missing remaining classification')
        require(all(allocated[oid] == weight(original[oid]['weight']) for oid in original),
                f'{cid}: original weights lost or inflated during subdivision')
        scores[cid] = score
    return scores


def definitions(data):
    return {c['id']: (c['title'], c['allocation'],
            {m['id']: tuple(m[k] for k in DEFINITION) for m in c['routes']}) for c in data['categories']}


def routes(data):
    return {m['id']: m for c in data['categories'] for m in c['routes']}


def comparison(old, new):
    if old is None:
        return {'kind': 'initial', 'delta_weight': None, 'newly_accepted': [], 'revoked': []}
    old_scores = validate(old, check_evidence_files=False)
    if old['baseline']['version'] != new['baseline']['version']:
        return {'kind': 'incomparable', 'delta_weight': None, 'newly_accepted': [], 'revoked': []}
    require(old['basis'] == new['basis'] and old['basis_sha256'] == new['basis_sha256'] and definitions(old) == definitions(new),
            'acceptance definition changed without a baseline version change')
    before, after = routes(old), routes(new)
    delta = sum(validate(new).values(), Fraction()) - sum(old_scores.values(), Fraction())
    return {'kind': 'same_baseline', 'delta_weight': str(delta),
            'newly_accepted': sorted(k for k in after if after[k]['status'] == 'accepted' and before[k]['status'] != 'accepted'),
            'revoked': sorted(k for k in after if after[k]['status'] != 'accepted' and before[k]['status'] == 'accepted')}


def summarize(data, previous=None):
    scores = validate(data)
    total = sum(scores.values(), Fraction())
    full = sum(s == 1 for s in scores.values())
    return {'baseline': data['baseline']['version'], 'as_of': data['as_of'], 'categories': len(scores),
            'accepted_weight': str(total), 'acceptance_percent': float(total / len(scores) * 100),
            'fully_accepted_categories': full, 'full_acceptance_percent': float(Fraction(full, len(scores)) * 100),
            'scores': {k: str(v) for k, v in scores.items()}, 'comparison': comparison(previous, data),
            'remaining': [k for k, m in routes(data).items() if m['status'] != 'accepted']}


def link(path):
    return f'[{path}](../../{quote(path, safe="/.-_")})'


def render(data, previous=None):
    result = summarize(data, previous)
    diff = result['comparison']
    out = ['# rs5250の利用経路別受入進捗', '',
           f'基準版 {result["baseline"]}、集計日 {data["as_of"]}、製品証拠の基準commit `{data["source_revision"]}`。', '',
           f'**受入達成度 {result["acceptance_percent"]:.1f}％**（受入重み {result["accepted_weight"]}／14）。',
           f'補助の完全受入率 {result["full_acceptance_percent"]:.1f}％（全経路受入済み {result["fully_accepted_categories"]}／14分類）。', '',
           '固定された受入範囲の達成度を示す。工数、納期、タスク・work・テスト・commit件数は計算に使用しない。',
           '旧概算60％、旧親チェック8／14とは基準が異なり比較不能。初版の再算定による数字の差は開発増分へ加算しない。', '']
    if diff['kind'] == 'same_baseline':
        delta = Fraction(diff['delta_weight'])
        out += [f'同一基準の前回差 {delta}／14（{float(delta / 14 * 100):+.1f}ポイント）。',
                '新たな受入経路 ' + ('、'.join(diff['newly_accepted']) or 'なし') + '。',
                '受入の取り消し ' + ('、'.join(diff['revoked']) or 'なし') + '。', '']
    else:
        out += [('初版につき前回差は比較不能。実開発による新完了は集計していない。' if diff['kind'] == 'initial'
                 else '基準版が異なるため比較不能。新完了とポイント差を算出しない。'), '']
    out += ['前回の公表JSONを保存して比較する。初版の比較元は同じ初回スナップショットであり、差は0となる。', '',
            '| 分類 | 対象 | 受入重み／1 | 完全受入 |', '|---|---|---:|---|']
    for c in data['categories']:
        value = result['scores'][c['id']]
        out.append(f'| {c["id"]} | {c["title"]} | {value} | {"済" if value == "1" else "残あり"} |')
    out += ['', '## 経路と証拠', '']
    for c in data['categories']:
        out += [f'### {c["id"]} {c["title"]}', '', c['allocation'], '']
        for m in c['routes']:
            state = '受入済み' if m['status'] == 'accepted' else {'unimplemented':'未実装','unverified':'未検証','unknown_scope':'範囲不明'}[m['remaining_kind']]
            out += [f'- `{m["id"]}` [{state}] {m["title"]}（{m["environment"]}、重み {m["weight"]}）',
                    f'  - 受入条件 — {m["acceptance"]}', f'  - 判定 — {m["note"]}']
            if m['evidence']:
                for role, paths in m['evidence'].items():
                    out.append(f'  - {role} — ' + '、'.join(link(p) for p in paths))
        out.append('')
    out += ['## 残り経路', '', '、'.join(result['remaining']) or 'なし', '',
            '[更新規約](policy.md) / [JSON台帳](progress.json) / [固定重みの基準](progress-basis-v1.json)', '']
    return '\n'.join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--data', type=Path, default=DEFAULT)
    parser.add_argument('--previous', type=Path)
    parser.add_argument('--json', action='store_true')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--check', action='store_true')
    mode.add_argument('--write', action='store_true')
    args = parser.parse_args()
    data = load(args.data)
    previous_path = args.previous or (repo_path(data['previous']) if data['previous'] else None)
    previous = load(previous_path) if previous_path else None
    rendered = render(data, previous)
    summary = summarize(data, previous)
    if args.check:
        require(REPORT.read_text(encoding='utf-8') == rendered, 'progress.md differs from the ledger or comparison')
        print(f'OK {summary["acceptance_percent"]:.1f}% / full {summary["full_acceptance_percent"]:.1f}%')
    elif args.write:
        REPORT.write_text(rendered, encoding='utf-8')
        print(f'updated {REPORT.relative_to(ROOT)}')
    elif args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2))
    else:
        print(rendered, end='')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, AttributeError) as error:
        print(f'error: {error}', file=sys.stderr)
        sys.exit(1)
