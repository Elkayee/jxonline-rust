import unittest
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
import sync_wudu as w


class WuduTests(unittest.TestCase):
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

    def test_include_with_statement_is_rejected(self):
        source = b'Include("daiyitoushi.lua"); SetTask(10,123)\nfunction main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n common_talk()\nend;\nfunction common_talk()\nend\n'
        with self.assertRaises(w.sync.SyncError):
            w.patch_master(source)

    def test_unrecognized_legacy_suffix_is_rejected(self):
        source = b'function main()\nend\nfunction oldMain()\nend\nfunction oldentence()\n common_talk()\n SetTask(10,123)\nend;\nfunction common_talk()\nend\n'
        with self.assertRaises(w.sync.SyncError):
            w.patch_master(source)
