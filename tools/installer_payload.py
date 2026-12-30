#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds the encrypted data payload (data.qfdat) shipped by the installers.

The payload layout matches ext/quantfalcon-native/src/data_pack.rs:
`QFPACK01` magic, 16-byte pack id, 12-byte nonce, then a ChaCha20 (RFC 8439,
counter starts at 0) stream of entries: u16 path length (0 ends the archive),
UTF-8 relative path with `/` separators, u64 size, file bytes.

ChaCha20 comes from `cryptography` or `pycryptodome` when installed; a slow
pure-Python fallback keeps the script working without either package.
"""

import os
import struct
from pathlib import Path

PAYLOAD_NAME = "data.qfdat"
MAGIC = b"QFPACK01"
# Keep in sync with KEY_A ^ KEY_B in ext/quantfalcon-native/src/data_pack.rs.
KEY = bytes.fromhex("56aa9efec29d07a06f0699473307c18e75e6b0bb48d6c1067b43d44cc3dbc036")

ROOT_FILES = (
    "wenhua.ini",
    "NewsServer.ini",
    "Option.ini",
    "TASServer.ini",
    "DeltaMethod.ini",
    "config.ini",
    "PassWord.ini",
    "LoginType.ini",
    "newsclass.ini",
    "newslink.json",
    "ADNewsClass.json",
    "GlobalCom.dll",
    "mytrader_whsp.exe",
)
DATA_DIRS = ("page", "sys", "WHData", "Data")
PRIVATE_LOGIN_DIR = Path("ext") / "quantfalcon-native" / "private"
PRIVATE_LOGIN_FILES = (
    "request.rs",
    "news_login.rs",
    "tas_login.rs",
    "credentials.rs",
    "defaults.rs",
    "channel1.rs",
    "channel1_test1.rs",
    "credentials_test1.rs",
    "defaults_test1.rs",
    "news_login_test1.rs",
    "tas_login_test1.rs",
)


def check_private_login(root: Path) -> None:
    """Refuses to package without the local login component.

    The private folder is gitignored, so a fresh clone on another machine has
    none of these files; the app then builds with fail-closed login stubs and
    stops at "TCP 已连接，等待输入账号密码" even when data is bundled.
    """
    private = root / PRIVATE_LOGIN_DIR
    missing = [name for name in PRIVATE_LOGIN_FILES if not (private / name).is_file()]
    if missing:
        raise SystemExit(
            f"Private login component is missing in {private}: {', '.join(missing)}. "
            "Copy the whole ext/quantfalcon-native/private folder (the 11 login .rs files, "
            "local_values.txt and data/) from the Windows machine to this repository before packaging; "
            "without it the app cannot build login frames and stays at '等待输入账号密码'."
        )


def collect_entries(data_source: Path) -> list[tuple[str, Path]]:
    entries: list[tuple[str, Path]] = []
    for name in ROOT_FILES:
        src = data_source / name
        if not src.is_file():
            raise SystemExit(f"Missing required data file: {src}")
        entries.append((name, src))
    for src in data_source.glob("*.dat"):
        if src.is_file():
            entries.append((src.name, src))
    sync_source = data_source / "syncfile"
    if sync_source.is_dir():
        for src in sync_source.glob("*Weight.dat"):
            if src.is_file():
                entries.append((f"syncfile/{src.name}", src))
    for name in DATA_DIRS:
        src = data_source / name
        if not src.is_dir():
            raise SystemExit(f"Missing required data directory: {src}")
        for path in src.rglob("*"):
            if path.is_file():
                entries.append((path.relative_to(data_source).as_posix(), path))
    entries.sort(key=lambda item: item[0])
    return entries


def _rotl(value: int, shift: int) -> int:
    return ((value << shift) & 0xFFFFFFFF) | (value >> (32 - shift))


def _chacha20_block(key: bytes, counter: int, nonce: bytes) -> bytes:
    state = list(struct.unpack("<4I", b"expand 32-byte k"))
    state += list(struct.unpack("<8I", key))
    state += [counter & 0xFFFFFFFF]
    state += list(struct.unpack("<3I", nonce))
    working = state[:]

    def quarter(a: int, b: int, c: int, d: int) -> None:
        working[a] = (working[a] + working[b]) & 0xFFFFFFFF
        working[d] = _rotl(working[d] ^ working[a], 16)
        working[c] = (working[c] + working[d]) & 0xFFFFFFFF
        working[b] = _rotl(working[b] ^ working[c], 12)
        working[a] = (working[a] + working[b]) & 0xFFFFFFFF
        working[d] = _rotl(working[d] ^ working[a], 8)
        working[c] = (working[c] + working[d]) & 0xFFFFFFFF
        working[b] = _rotl(working[b] ^ working[c], 7)

    for _ in range(10):
        quarter(0, 4, 8, 12)
        quarter(1, 5, 9, 13)
        quarter(2, 6, 10, 14)
        quarter(3, 7, 11, 15)
        quarter(0, 5, 10, 15)
        quarter(1, 6, 11, 12)
        quarter(2, 7, 8, 13)
        quarter(3, 4, 9, 14)
    out = [(working[i] + state[i]) & 0xFFFFFFFF for i in range(16)]
    return struct.pack("<16I", *out)


class _PureChaCha20:
    def __init__(self, key: bytes, nonce: bytes) -> None:
        self.key = key
        self.nonce = nonce
        self.counter = 0
        self.keystream = b""

    def update(self, data: bytes) -> bytes:
        out = bytearray(len(data))
        offset = 0
        while offset < len(data):
            if not self.keystream:
                self.keystream = _chacha20_block(self.key, self.counter, self.nonce)
                self.counter += 1
            take = min(len(self.keystream), len(data) - offset)
            chunk = data[offset:offset + take]
            stream = self.keystream[:take]
            self.keystream = self.keystream[take:]
            for index in range(take):
                out[offset + index] = chunk[index] ^ stream[index]
            offset += take
        return bytes(out)

    def finalize(self) -> bytes:
        return b""


class _CryptographyChaCha20:
    def __init__(self, key: bytes, nonce: bytes) -> None:
        from cryptography.hazmat.primitives.ciphers import Cipher, algorithms

        encryptor = Cipher(algorithms.ChaCha20(key, struct.pack("<I", 0) + nonce), mode=None).encryptor()
        self.encryptor = encryptor

    def update(self, data: bytes) -> bytes:
        return self.encryptor.update(data)

    def finalize(self) -> bytes:
        return self.encryptor.finalize()


class _PyCryptodomeChaCha20:
    def __init__(self, key: bytes, nonce: bytes) -> None:
        from Crypto.Cipher import ChaCha20

        self.cipher = ChaCha20.new(key=key, nonce=nonce)

    def update(self, data: bytes) -> bytes:
        return self.cipher.encrypt(data)

    def finalize(self) -> bytes:
        return b""


def make_stream(key: bytes, nonce: bytes):
    try:
        return _CryptographyChaCha20(key, nonce)
    except Exception:
        pass
    try:
        return _PyCryptodomeChaCha20(key, nonce)
    except Exception:
        pass
    return _PureChaCha20(key, nonce)


def build_payload(data_source: Path, target: Path) -> tuple[int, int]:
    """Encrypts data_source into target (data.qfdat); returns (files, bytes)."""
    entries = collect_entries(data_source)
    pack_id = os.urandom(16)
    nonce = os.urandom(12)
    stream = make_stream(KEY, nonce)
    target.parent.mkdir(parents=True, exist_ok=True)
    temp = target.with_name(target.name + ".tmp")
    total = 0
    with temp.open("wb") as out:
        out.write(MAGIC)
        out.write(pack_id)
        out.write(nonce)
        for relative, path in entries:
            encoded = relative.encode("utf-8")
            if not encoded or len(encoded) > 4096:
                raise SystemExit(f"Invalid payload entry path: {relative}")
            size = path.stat().st_size
            out.write(stream.update(struct.pack("<H", len(encoded)) + encoded + struct.pack("<Q", size)))
            with path.open("rb") as handle:
                while True:
                    chunk = handle.read(1024 * 1024)
                    if not chunk:
                        break
                    out.write(stream.update(chunk))
            total += size
        out.write(stream.update(struct.pack("<H", 0)))
        tail = stream.finalize()
        if tail:
            out.write(tail)
    os.replace(temp, target)
    return len(entries), total
