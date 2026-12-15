#!/bin/sh
# Installs a new Factory page on a machine prepared by setup.sh. Runs as root from the directory
# the archive was unpacked into (the CI's Deploy job does this). The page is swapped in one rename
# so visitors never see a half copy; the old addresses' directories are emptied (they only redirect).
set -eu

WEB_DIR=/var/www/html/factory
# The addresses it had before: their directories stay, empty (setup.sh).
OLD_DIRS="/var/www/html/mobile /var/www/html/project-mobile"

[ -d "$WEB_DIR" ] || { echo "error: $WEB_DIR is missing: run setup.sh first" >&2; exit 1; }
[ -f site/index.html ] || { echo "error: no site/ in $(pwd)" >&2; exit 1; }

new="$WEB_DIR.new"
old="$WEB_DIR.old"
rm -rf "$new" "$old"
cp -r site "$new"
chmod -R u=rwX,go=rX "$new"
mv "$WEB_DIR" "$old"
mv "$new" "$WEB_DIR"
rm -rf "$old"
for dir in $OLD_DIRS; do
    if [ -d "$dir" ] && [ -n "$(ls -A "$dir")" ]; then
        echo "==> emptying the old $dir"
        find "$dir" -mindepth 1 -delete
    fi
done
echo "==> installed in $WEB_DIR"
