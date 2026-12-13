"""Тестовый EVE SSO JWT для сквозной проверки обмена (share-e2e.sh): подписывается тестовым RSA-ключом
сервера (tests/fixtures/test_rsa.pem закрытого репозитория abyss-helper-server), claims — как у EVE SSO v2.
Аргументы: <pem> <character_id> <name> [client_id]."""
import sys, time, jwt

pem, cid, name = sys.argv[1], int(sys.argv[2]), sys.argv[3]
client_id = sys.argv[4] if len(sys.argv) > 4 else "fdb503294f5d49f38cde1dc063c2756b"
now = int(time.time())
claims = {
    "scp": ["esi-assets.read_assets.v1"], "jti": f"e2e-{cid}-{now}", "kid": "JWT-Signature-Key",
    "sub": f"CHARACTER:EVE:{cid}", "azp": client_id, "tenant": "tranquility", "tier": "live", "region": "world",
    "aud": [client_id, "EVE Online"], "name": name, "owner": f"owner-{cid}",
    "exp": now + 1200, "iat": now, "iss": "https://login.eveonline.com",
}
with open(pem, "rb") as f:
    key = f.read()
print(jwt.encode(claims, key, algorithm="RS256", headers={"kid": "JWT-Signature-Key"}))
