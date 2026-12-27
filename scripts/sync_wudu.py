#!/usr/bin/env python3
"""Đồng bộ Ngũ Độc và vá cục bộ hai NPC (#649)."""
import argparse
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sync_quest_data as sync

MANIFEST = Path(__file__).with_name('wudu_data_manifest.json')
RECRUITER = 'script/global/各派接引弟子/五毒接引弟子.lua'
MASTER = 'script/江南区/五毒教/总寨/npc/路人_教主黑面郎君.lua'


def patch_recruiter(raw):
    old, new = b'add_wu(GetLevel())', b'add_wu(10)'
    if raw.count(old) == 1:
        return raw.replace(old, new)
    if old not in raw and raw.count(new) == 1:
        return raw
    raise sync.SyncError(f'{RECRUITER}: không nhận diện lời nhập môn')


def patch_master(raw):
    eol = b'\r\n' if b'\r\n' in raw else b'\n'
    def section(name):
        matches = list(re.finditer(rb'(?m)^function ' + name + rb'\(\)', raw))
        if len(matches) != 1:
            raise sync.SyncError(f'{MASTER}: cần đúng một hàm {name!r}')
        return matches[0].start()
    start, old, legacy, tail = [section(n) for n in (b'main', b'oldMain', b'oldentence', b'common_talk')]
    if not start < old < legacy < tail:
        raise sync.SyncError(f'{MASTER}: thứ tự hàm không hợp lệ')
    head = raw[:start]
    hooks = (b'allbrother', b'daiyitoushi', b'lv120skill', b'dailogsys', b'mastergift', b'vt06', b'vng_event')
    include_line = re.compile(rb'''[ \t]*Include[ \t]*\([ \t]*(?:"(?:[^"\\\r\n]|\\.)*"|'(?:[^'\\\r\n]|\\.)*'|\[\[[^\r\n]*\]\])[ \t]*\)[ \t]*;?[ \t]*(?:--[^\r\n]*)?(?:\r?\n|$)''')
    kept = []
    for line in head.splitlines(keepends=True):
        if b'Include' in line and any(h in line.lower() for h in hooks):
            if include_line.fullmatch(line) is None:
                raise sync.SyncError(f'{MASTER}: Include có nội dung chưa nhận diện')
        else:
            kept.append(line)
    head = b''.join(kept)
    entry = b'function main()\n\toldMain()\nend\nfunction oldMain()\n\toldentence()\nend;\n'.replace(b'\n', eol)
    block = raw[legacy:tail]
    pattern = rb'(?m)^[ \t]*local tbDes = [^\r\n]*daiyitoushi_main\(3\)[^\r\n]*common_talk[^\r\n]*\r?\n(?:[ \t]*\r?\n)*[ \t]*Say\([^\r\n]*getn\(tbDes\)[^\r\n]*\r?\n'
    block, count = re.subn(pattern, b'\tcommon_talk()' + eol, block)
    if count > 1 or not re.search(rb'(?m)^[ \t]*common_talk\(\)[ \t]*\r?\nend;?[ \t]*(?:\r?\n)*\Z', block):
        raise sync.SyncError(f'{MASTER}: không nhận diện menu')
    result = head + entry + block + raw[tail:]
    if any(h in result for h in (b'tbVNG_LY2011', b'allbrother_0801', b'vt06_', b'lvl120skill', b'daiyitoushi')):
        raise sync.SyncError(f'{MASTER}: còn hook hậu SHXT')
    return result


def patch(root, check=False):
    writes, expected = {}, {}
    for rel, fn in ((RECRUITER, patch_recruiter), (MASTER, patch_master)):
        path = sync.safe(root, rel)
        if not path.is_file():
            raise sync.SyncError(f'Thiếu {rel}')
        original = path.read_bytes()
        updated = fn(original)
        if original != updated:
            writes[path], expected[path] = updated, original
    if writes and not check:
        sync.commit_files(writes, expected)
    return list(writes)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--patch-only', action='store_true')
    parser.add_argument('--check', action='store_true')
    parser.add_argument('server_root', nargs='?', type=Path, default=Path('data/server'))
    args, rest = parser.parse_known_args()
    try:
        if not args.patch_only:
            output_parser = argparse.ArgumentParser(add_help=False)
            output_parser.add_argument('--output', type=Path, default=Path('data'))
            output, _ = output_parser.parse_known_args()
            rc = sync.main(MANIFEST)
            if rc:
                return rc
            args.server_root = output.output / 'server'
        changed = patch(args.server_root, args.check)
        print(f'{len(changed)} file cần vá')
        return int(args.check and bool(changed))
    except (OSError, ValueError, sync.SyncError) as error:
        print(f'LỖI: {error}')
        return 1

if __name__ == '__main__':
    raise SystemExit(main())
