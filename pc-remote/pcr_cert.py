# -*- coding: utf-8 -*-
"""公開のビルドの Windows で、自己署名の証明書（EC P-256・PEM）を Python に同梱の OpenSSL（libcrypto）で作る。
Git の openssl が無い PC でもサーバーが起きるように。形は pc_remote.ensure_cert の openssl req -x509 と同じ（PKCS#8 の鍵・CN・SHA-256）。"""
import ctypes
import os
import secrets
import ssl  # noqa: F401 — 同梱の libcrypto を読み込ませる（自分では道を探さない）

DLLS = ("libcrypto-3.dll", "libcrypto-3-x64.dll", "libcrypto-3-arm64.dll")
_P, _L, _I, _S = ctypes.c_void_p, ctypes.c_long, ctypes.c_int, ctypes.c_char_p
_FUNCS = {   # 名前: (返り, 引数)
    "EVP_PKEY_CTX_new_from_name": (_P, [_P, _S, _S]), "EVP_PKEY_keygen_init": (_I, [_P]), "EVP_PKEY_CTX_set_group_name": (_I, [_P, _S]),
    "EVP_PKEY_generate": (_I, [_P, _P]), "EVP_PKEY_CTX_free": (None, [_P]), "EVP_PKEY_free": (None, [_P]), "EVP_sha256": (_P, []),
    "X509_new": (_P, []), "X509_free": (None, [_P]), "X509_set_version": (_I, [_P, _L]), "X509_get_serialNumber": (_P, [_P]),
    "ASN1_INTEGER_set_uint64": (_I, [_P, ctypes.c_uint64]), "X509_getm_notBefore": (_P, [_P]), "X509_getm_notAfter": (_P, [_P]),
    "X509_gmtime_adj": (_P, [_P, _L]), "X509_set_pubkey": (_I, [_P, _P]), "X509_get_subject_name": (_P, [_P]),
    "X509_NAME_add_entry_by_txt": (_I, [_P, _S, _I, _S, _I, _I, _I]), "X509_set_issuer_name": (_I, [_P, _P]),
    "X509V3_EXT_conf_nid": (_P, [_P, _P, _I, _S]), "X509_add_ext": (_I, [_P, _P, _I]), "X509_EXTENSION_free": (None, [_P]),
    "X509_sign": (_I, [_P, _P, _P]), "BIO_new": (_P, [_P]), "BIO_s_mem": (_P, []), "BIO_free": (_I, [_P]), "BIO_ctrl": (_L, [_P, _I, _L, _P]),
    "PEM_write_bio_PrivateKey": (_I, [_P, _P, _P, _P, _I, _P, _P]), "PEM_write_bio_X509": (_I, [_P, _P]),
}


def _lib():
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.GetModuleHandleW.restype, k.GetModuleHandleW.argtypes = ctypes.c_void_p, [ctypes.c_wchar_p]
    for name in DLLS:   # もう読み込まれている物だけ（PATH から別の DLL を拾わない）
        h = k.GetModuleHandleW(name)
        if h:
            lib = ctypes.CDLL(name, handle=h)
            for fn, (res, args) in _FUNCS.items():
                f = getattr(lib, fn)
                f.restype, f.argtypes = res, args
            return lib
    raise OSError("OpenSSL が読み込まれていない")


def _need(got):
    if not got or (isinstance(got, int) and got < 0):
        raise OSError("OpenSSL の呼び出しに失敗")
    return got


def _pem(c, write):
    bio = _need(c.BIO_new(c.BIO_s_mem()))
    try:
        _need(write(bio))
        data = ctypes.c_void_p()
        n = _need(c.BIO_ctrl(bio, 3, 0, ctypes.byref(data)))   # BIO_CTRL_INFO＝中身の位置と長さ
        return ctypes.string_at(data, n)
    finally:
        c.BIO_free(bio)


def make(cert_path, key_path, cn, days):
    """秘密の鍵（PKCS#8）と自己署名の証明書を PEM で書く（書き上がってから名前を替える）。"""
    c = _lib()
    ctx = key = x = None
    try:
        ctx = _need(c.EVP_PKEY_CTX_new_from_name(None, b"EC", None))
        _need(c.EVP_PKEY_keygen_init(ctx))
        _need(c.EVP_PKEY_CTX_set_group_name(ctx, b"P-256"))
        key = ctypes.c_void_p()
        _need(c.EVP_PKEY_generate(ctx, ctypes.byref(key)))
        x = _need(c.X509_new())
        _need(c.X509_set_version(x, 2))   # v3
        _need(c.ASN1_INTEGER_set_uint64(c.X509_get_serialNumber(x), secrets.randbits(63) or 1))
        _need(c.X509_gmtime_adj(c.X509_getm_notBefore(x), 0))
        _need(c.X509_gmtime_adj(c.X509_getm_notAfter(x), days * 86400))
        _need(c.X509_set_pubkey(x, key))
        name = c.X509_get_subject_name(x)
        _need(c.X509_NAME_add_entry_by_txt(name, b"CN", 0x1001, cn.encode("ascii"), -1, -1, 0))   # MBSTRING_ASC
        _need(c.X509_set_issuer_name(x, name))
        ext = _need(c.X509V3_EXT_conf_nid(None, None, 87, b"critical,CA:TRUE"))   # 87＝basicConstraints
        try:
            _need(c.X509_add_ext(x, ext, -1))
        finally:
            c.X509_EXTENSION_free(ext)
        _need(c.X509_sign(x, key, c.EVP_sha256()))
        out = ((key_path, _pem(c, lambda b: c.PEM_write_bio_PrivateKey(b, key, None, None, 0, None, None))),
               (cert_path, _pem(c, lambda b: c.PEM_write_bio_X509(b, x))))
    finally:
        if x:
            c.X509_free(x)
        if key:
            c.EVP_PKEY_free(key)
        if ctx:
            c.EVP_PKEY_CTX_free(ctx)
    for path, body in out:
        tmp = "%s.%d.tmp" % (path, os.getpid())
        with open(tmp, "wb") as f:
            f.write(body)
        os.replace(tmp, path)
