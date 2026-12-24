#!/bin/bash
# Tests the Odoo app in odoo/ and LabelForge's side of it in a real Odoo 20,
# in throwaway containers. Needs Docker, Node and `cargo build -p labelforge-dev`.
set -euo pipefail
cd "$(dirname "$0")/.."
name=lf-odoo-test
port=${PORT:-8169}
clean() { docker rm -f "$name" "$name-db" >/dev/null 2>&1 || true; docker network rm "$name" >/dev/null 2>&1 || true; }
# KEEP=1 leaves Odoo running afterwards, to try things by hand.
[ -n "${KEEP:-}" ] || trap clean EXIT
clean
docker network create "$name" >/dev/null
docker run -d --name "$name-db" --network "$name" -e POSTGRES_USER=odoo -e POSTGRES_PASSWORD=odoo -e POSTGRES_DB=postgres postgres:16 >/dev/null
docker run -d --name "$name" --network "$name" -p "127.0.0.1:$port:8069" -v "$PWD/odoo:/mnt/extra-addons:ro" --entrypoint sleep odoo:20 infinity >/dev/null
db=(--db_host "$name-db" --db_user odoo --db_password odoo -d shop)
until docker exec "$name-db" pg_isready -h 127.0.0.1 -U odoo -q; do sleep 1; done

echo "Installing and testing the Odoo app"
docker exec "$name" odoo "${db[@]}" -i mrp,labelforge --without-demo --test-tags /labelforge,/labelforge_mrp --stop-after-init > /tmp/$name.log 2>&1 \
  || { grep -A25 -E " (ERROR|CRITICAL) " /tmp/$name.log; exit 1; }
grep -oE "[0-9]+ failed, .* tests" /tmp/$name.log

docker exec -d "$name" odoo "${db[@]}" --http-interface 0.0.0.0
key=$(docker exec -i "$name" odoo shell "${db[@]}" --no-http 2>/dev/null <<'PY' | sed -n 's/^KEY=//p'
from datetime import datetime, timedelta
user = env.ref('base.user_admin')
key = env['res.users.apikeys'].with_user(user)._generate(scope='rpc', name='LabelForge', expiration_date=datetime.now() + timedelta(days=1))
env.cr.commit()
print('KEY=' + key)
PY
)
for _ in $(seq 60); do curl -sf --noproxy '*' -o /dev/null "http://127.0.0.1:$port/web/login" && break; sleep 1; done
[ -z "${KEEP:-}" ] || echo "ODOO_URL=http://127.0.0.1:$port ODOO_DB=shop ODOO_KEY=$key" > /tmp/$name.env
ODOO_URL="http://127.0.0.1:$port" ODOO_DB=shop ODOO_KEY="$key" node tools/odoo-test.cjs
