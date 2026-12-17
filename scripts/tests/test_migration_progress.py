#!/usr/bin/env python3
"""Guard the measurement boundary with corrupt ledgers and real CLI calls."""
import copy
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from fractions import Fraction

SCRIPT = Path(__file__).resolve().parents[1] / 'migration-progress.py'
spec = importlib.util.spec_from_file_location('migration_progress', SCRIPT)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)


class AcceptanceProgress(unittest.TestCase):
    def setUp(self):
        self.previous = m.load(m.ROOT / 'docs/migration/snapshots/initial.json')
        # Corruption/transition fixtures stay fixed when the live ledger advances.
        # Remap retired `web/` paths in the working copy so file-existence checks remain active
        # without mutating the immutable historical initial.json snapshot.
        self.data = copy.deepcopy(self.previous)
        retired = {
            'web/assets/terminal.js': 'ui/src/components/ScreenGrid.vue',
            'web/assets/terminal-screen.js': 'ui/src/native/screen.ts',
            'web/assets/printer.js': 'ui/src/components/PrinterPane.vue',
        }
        for category in self.data['categories']:
            for route in category['routes']:
                for role, paths in route.get('evidence', {}).items():
                    route['evidence'][role] = [retired.get(p, p) for p in paths]

    def rejected(self, mutate, message):
        mutate(self.data)
        with self.assertRaisesRegex((ValueError, KeyError), message):
            m.validate(self.data)

    def test_exact_fixed_totals_and_initial_comparison(self):
        result = m.summarize(self.data, self.previous)
        self.assertEqual(Fraction(result['accepted_weight']), Fraction(1121, 120))
        self.assertEqual(result['fully_accepted_categories'], 7)
        self.assertEqual(len(m.routes(self.data)), 133)
        self.assertEqual(result['comparison']['delta_weight'], '0')
        self.assertEqual(result['comparison']['newly_accepted'], [])
        self.assertEqual(m.comparison(None, self.data)['kind'], 'initial')

    def test_missing_or_reweighted_category(self):
        self.rejected(lambda d: d['categories'].pop(), 'T1 through T14')
        self.setUp()
        self.rejected(lambda d: d['categories'][0].update(weight='2/1'), 'category weight')

    def test_duplicate_route_and_json_keys(self):
        self.rejected(lambda d: d['categories'][0]['routes'].append(copy.deepcopy(d['categories'][0]['routes'][0])), 'duplicate id')
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'duplicate.json'
            path.write_text('{"status": "accepted", "status": "remaining"}')
            with self.assertRaisesRegex(ValueError, 'duplicate JSON key'):
                m.load(path)

    def test_acceptance_requires_all_three_evidence_roles(self):
        for role in ('implementation', 'integration', 'review'):
            with self.subTest(role=role):
                self.setUp()
                self.rejected(lambda d: d['categories'][0]['routes'][0]['evidence'].pop(role), 'incomplete acceptance evidence')

    def test_evidence_path_restrictions(self):
        for path in ('docs/missing-evidence-xyz.md', '../ts5250/README.md', '/etc/passwd'):
            with self.subTest(path=path):
                with self.assertRaisesRegex(ValueError, 'missing evidence|unsafe evidence'):
                    m.repo_path(path)
        with tempfile.TemporaryDirectory(dir=m.ROOT) as tmp:
            link = Path(tmp) / 'outside'
            link.symlink_to('/etc/passwd')
            with self.assertRaisesRegex(ValueError, 'missing evidence'):
                m.repo_path(str(link.relative_to(m.ROOT)))

    def test_fraction_and_basis_fingerprint(self):
        for value in ('0/1', '1/0', '2/4', '-1/2', 0.5, '1', '0.5'):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    m.weight(value)
        self.rejected(lambda d: d.update(basis_sha256='0' * 64), 'fingerprint')

    def test_remaining_needs_explicit_reason(self):
        route = next(r for r in m.routes(self.data).values() if r['status'] == 'remaining')
        route['remaining_kind'] = None
        with self.assertRaisesRegex(ValueError, 'missing remaining classification'):
            m.validate(self.data)

    def test_new_acceptance_and_revocation_use_weight_not_counts(self):
        new = next(r for r in m.routes(self.data).values() if r['status'] == 'remaining')
        revoked = self.data['categories'][0]['routes'][0]
        new.update(status='accepted', remaining_kind=None, evidence=copy.deepcopy(revoked['evidence']))
        revoked.update(status='remaining', remaining_kind='unverified')
        result = m.summarize(self.data, self.previous)
        delta = Fraction(new['weight']) - Fraction(revoked['weight'])
        self.assertEqual(Fraction(result['comparison']['delta_weight']), delta)
        self.assertEqual(result['comparison']['newly_accepted'], [new['id']])
        self.assertEqual(result['comparison']['revoked'], [revoked['id']])
        self.assertIn(revoked['id'], result['remaining'])
        self.assertNotIn(new['id'], result['remaining'])

    def split_route(self):
        category = self.data['categories'][0]
        original = category['routes'].pop(0)
        for suffix in ('a', 'b'):
            part = copy.deepcopy(original)
            part['id'] += '-' + suffix
            part['title'] += ' ' + suffix
            part['weight'] = str(Fraction(original['weight']) / 2)
            category['routes'].append(part)
        return category

    def test_split_conserves_origin_and_forces_new_comparison_basis(self):
        before = m.validate(self.data)
        self.split_route()
        self.assertEqual(m.validate(self.data), before)
        with self.assertRaisesRegex(ValueError, 'without a baseline version'):
            m.comparison(self.previous, self.data)
        self.data['baseline']['version'] = 'rs5250-acceptance-v2'
        result = m.comparison(self.previous, self.data)
        self.assertEqual(result['kind'], 'incomparable')
        self.assertIsNone(result['delta_weight'])
        self.assertEqual(result['newly_accepted'], [])

    def test_split_cannot_redistribute_weight_between_origins(self):
        category = self.split_route()
        category['routes'][-1]['weight'] = '1/8'
        category['routes'][0]['id'] += '-changed'
        category['routes'][0]['weight'] = '5/8'
        # Category still totals one; per-origin conservation must reject it.
        self.assertEqual(sum(Fraction(r['weight']) for r in category['routes']), 1)
        with self.assertRaisesRegex(ValueError, 'original weights lost'):
            m.validate(self.data)

    def test_definition_changes_cannot_masquerade_as_development(self):
        category = self.data['categories'][0]
        category['routes'][0]['acceptance'] += ' new requirement'
        with self.assertRaisesRegex(ValueError, 'initial definition changed'):
            m.validate(self.data)

    def test_cli_json_check_and_stale_report(self):
        result = subprocess.run([sys.executable, str(SCRIPT), '--json'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        live = m.load(m.DEFAULT)
        self.assertEqual(Fraction(json.loads(result.stdout)['accepted_weight']), sum(m.validate(live).values(), Fraction()))
        result = subprocess.run([sys.executable, str(SCRIPT), '--check'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        with tempfile.TemporaryDirectory() as tmp:
            changed = Path(tmp) / 'changed.json'
            self.data['as_of'] = '1900-01-01'
            changed.write_text(json.dumps(self.data))
            result = subprocess.run([sys.executable, str(SCRIPT), '--data', str(changed), '--check'], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('differs from the ledger', result.stderr)


if __name__ == '__main__':
    unittest.main()
