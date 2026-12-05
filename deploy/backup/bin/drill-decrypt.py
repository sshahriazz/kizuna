"""Restore drill: open a sample of restored message bodies (slice 2.11).

stdin: rows of channel_id, id, author_id, kind, key_id, body_ct (hex),
body_nonce (hex), wrapped DEK (Transit `vault:vN:...`), tab-separated.
Unwraps each data key once with the restored OpenBao's KEK (AppRole login
as the kizuna server, Transit decrypt), then opens each body with
AES-256-GCM and the AAD of modules/messaging `body_aad`:
"messaging.messages.body_ct" | channel | message | author | kind | key.
Prints "<opened>/<sampled>" only: never a key or any plaintext.
"""

import base64
import json
import os
import sys
import urllib.request
import uuid

from cryptography.hazmat.primitives.ciphers.aead import AESGCM

BAO = os.environ.get("DRILL_OPENBAO_ADDR", "http://drill-openbao:8200")
KEK = f"kizuna-{os.environ['KIZUNA_ENV']}-kek"
TAG = b"messaging.messages.body_ct"


def call(path, body, token=None):
    headers = {"content-type": "application/json"}
    if token:
        headers["X-Vault-Token"] = token
    req = urllib.request.Request(f"{BAO}/v1/{path}", data=json.dumps(body).encode(), headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=15) as r:
        raw = r.read()
        return json.loads(raw) if raw else {}


def main():
    rows = [line.rstrip("\n").split("\t") for line in sys.stdin if line.strip()]
    if not rows:
        print("0/0")
        return
    token = call("auth/approle/login", {"role_id": os.environ["OPENBAO_ROLE_ID"],
                                        "secret_id": os.environ["OPENBAO_SECRET_ID"]})["auth"]["client_token"]
    keys, opened = {}, 0
    try:
        for channel, message, author, kind, key_id, ct, nonce, wrapped in rows:
            if key_id not in keys:
                plain = call(f"transit/decrypt/{KEK}", {"ciphertext": wrapped}, token)["data"]["plaintext"]
                keys[key_id] = base64.b64decode(plain)
            aad = (TAG + uuid.UUID(channel).bytes + uuid.UUID(message).bytes + uuid.UUID(author).bytes
                   # Kind::from_db / as_byte: system (2) is 2, everything else reads as default (0)
                   + bytes([2 if int(kind) == 2 else 0]) + uuid.UUID(key_id).bytes)
            try:
                AESGCM(keys[key_id]).decrypt(bytes.fromhex(nonce), bytes.fromhex(ct), aad)
                opened += 1
            except Exception:  # noqa: BLE001 - a body that doesn't open is the finding
                pass
    finally:
        try:
            call("auth/token/revoke-self", {}, token)
        except Exception:  # noqa: BLE001
            pass
        keys.clear()
    print(f"{opened}/{len(rows)}")


if __name__ == "__main__":
    main()
