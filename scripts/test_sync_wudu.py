import unittest
import hashlib
import tempfile
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
import sync_wudu as w


class WuduTests(unittest.TestCase):
    def test_fallback_hash_and_client_precedence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            client, server, output = (root / name for name in ('client', 'server', 'output'))
            rel = 'script/test.lua'
            source = server / rel
            source.parent.mkdir(parents=True)
            source.write_bytes(b'original')
            manifest = {'scripts': [rel], 'server_script_inventory': [
                {'path': rel, 'sha256': hashlib.sha256(b'original').hexdigest()}
            ]}
            w.verify_fallbacks(client, server, output, manifest)
            source.write_bytes(b'changed')
            with self.assertRaises(w.sync.SyncError):
                w.verify_fallbacks(client, server, output, manifest)
            preferred = client / rel
            preferred.parent.mkdir(parents=True)
            preferred.write_bytes(b'client')
            w.verify_fallbacks(client, server, output, manifest)

    def test_invalid_patch_does_not_write(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            recruiter = root / w.RECRUITER
            master = root / w.MASTER
            recruiter.parent.mkdir(parents=True)
            master.parent.mkdir(parents=True)
            recruiter.write_bytes(b'add_wu(GetLevel())')
            master.write_bytes(b'unknown')
            with self.assertRaises(w.sync.SyncError):
                w.patch(root)
            self.assertEqual(recruiter.read_bytes(), b'add_wu(GetLevel())')

    def test_recruiter(self):
        result = w.patch_recruiter(b'add_wu(GetLevel())')
        self.assertEqual(result, b'add_wu(10)')
        self.assertEqual(w.patch_recruiter(result), result)
        with self.assertRaises(w.sync.SyncError):
            w.patch_recruiter(b'add_wu(90)')

    def test_master_preserves_quest_tail(self):
        source = b'''function main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n local tbDes = {"#daiyitoushi_main(3)", "common_talk"};\n Say("x", getn(tbDes), tbDes);\nend;\nfunction common_talk()\n SetTask(10,123)\nend\n'''
        result = w.patch_master(source)
        self.assertTrue(result.endswith(source[source.index(b'function common_talk'):]))
        self.assertEqual(w.patch_master(result), result)
        self.assertNotIn(b'daiyitoushi', result)

    def test_unknown_master_fails(self):
        with self.assertRaises(w.sync.SyncError):
            w.patch_master(b'function main() end')

    def test_commented_include_is_preserved(self):
        source = b'-- [stripped post-SHXT] Include("mastergift.lua")\nfunction main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n common_talk()\nend;\nfunction common_talk()\nend\n'
        self.assertTrue(w.patch_master(source).startswith(source.splitlines(keepends=True)[0]))

    def test_include_with_statement_is_rejected(self):
        source = b'Include("daiyitoushi.lua"); SetTask(10,123)\nfunction main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n common_talk()\nend;\nfunction common_talk()\nend\n'
        with self.assertRaises(w.sync.SyncError):
            w.patch_master(source)

    def test_unrecognized_legacy_suffix_is_rejected(self):
        source = b'function main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n common_talk()\n SetTask(10,123)\nend;\nfunction common_talk()\nend\n'
        with self.assertRaises(w.sync.SyncError):
            w.patch_master(source)
