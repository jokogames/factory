#!/usr/bin/env bash
# Puts Factory's page online at https://<host>/factory/ (the old /mobile/ and /project-mobile/ redirect there):
# packs the page, uploads it, runs setup.sh and install.sh there. The APK, the desktop game and the
# server are downloads from the GitHub release, which the page lists through the site's
# /shared/joko.js.
#
#   DEPLOY_HOST=example.org ./deploy/deploy.sh <version>
#
# Environment: DEPLOY_HOST (required), DEPLOY_USER (default root), DEPLOY_SSH_KEY (private key file,
# default ~/.ssh/id_ed25519).
set -euo pipefail
cd "$(dirname "$0")/.."

version=${1:?version expected, e.g. v0.2.0}
host=${DEPLOY_HOST:?DEPLOY_HOST is not set}
user=${DEPLOY_USER:-root}
key=${DEPLOY_SSH_KEY:-$HOME/.ssh/id_ed25519}
target="$user@$host"
ssh_opts=(-i "$key" -o BatchMode=yes -o ConnectTimeout=20)

say() { printf '==> %s\n' "$*"; }
die() { echo "error: $*" >&2; exit 1; }
[[ -f "$key" ]] || die "no SSH key at $key"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
say "staging $version"
mkdir -p "$stage/site"
cp deploy/setup.sh deploy/install.sh "$stage/"
cp deploy/site/* "$stage/site/"
cp logo/logo.svg "$stage/site/favicon.svg"
sed -i "s/__VERSION__/${version#v}/g" "$stage/site/index.html"
tar -czf "$stage.tar.gz" -C "$stage" .

remote=/tmp/factory-deploy
say "uploading to $host"
scp "${ssh_opts[@]}" "$stage.tar.gz" "$target:$remote.tar.gz"
rm -f "$stage.tar.gz"
say "installing"
# shellcheck disable=SC2029 # $remote is expanded locally on purpose.
ssh "${ssh_opts[@]}" "$target" "set -e
rm -rf $remote && mkdir -p $remote
tar -xzf $remote.tar.gz -C $remote
cd $remote && sh setup.sh && sh install.sh
rm -rf $remote $remote.tar.gz"

url="https://$host/factory/"
say "checking $url"
page=$(curl -s -o /dev/null -w '%{http_code}' "$url")
echo "    page $page"
[[ "$page" == 200 ]] || die "the page is not reachable at $url"
for path in mobile project-mobile; do
    old=$(curl -s -o /dev/null -w '%{http_code} %{redirect_url}' "https://$host/$path/")
    [[ "$old" == "301 $url" ]] || die "/$path/ does not redirect to $url ($old)"
done
curl -s "$url" | grep -q "${version#v}" || die "the page does not show ${version#v}"
say "online at $url"
