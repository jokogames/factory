#!/bin/sh
# Sets the machine up for Factory, once: run as root by the CI workflow's
# Deploy job just before install.sh, from the unpacked archive. Once the machine is set up it says
# so and does nothing.
#
# The site is a static page (the game and its server are downloads from the GitHub release): this
# makes the web directory and /etc/apache2/project-mobile.conf, which serves it at /factory/ and
# redirects the old addresses /mobile/ (until 2026-12-15) and /project-mobile/ there, and includes
# that file in the TLS virtual host
# before the other sites' own proxies. The old web directories stay, empty, so the site's Rails app
# (which takes every path without a folder there) leaves the redirects to Apache. The Apache step is
# checked with `apache2ctl configtest` and put back as it was if it fails.
set -eu

# The machine's Apache file keeps the game's first name: the virtual host already includes it.
NAME=project-mobile
SLUG=factory
OLD=mobile
WEB_DIR=/var/www/html/$SLUG
OLD_DIRS="/var/www/html/$NAME /var/www/html/$OLD"
CONF=/etc/apache2/$NAME.conf
STAMP=$(date +%Y%m%d-%H%M%S)

say() { echo "==> $1"; }
die() { echo "error: $1" >&2; exit 1; }

VHOST=$(apache2ctl -S 2>/dev/null | sed -n 's/^\*:443 .*(\(.*\):[0-9]*)$/\1/p' | head -1)
[ -n "$VHOST" ] || die "no TLS virtual host (*:443) found; the certificate is the maintainer's to make"
VHOST=$(readlink -f "$VHOST")

if [ -d "$WEB_DIR" ] && [ -f "$CONF" ] && grep -qF "Alias /$SLUG " "$CONF" \
    && grep -qF "Include $CONF" "$VHOST"; then
    say "the machine is already set up for $NAME"
    exit 0
fi

say "the web directory"
# shellcheck disable=SC2086 # a list of directories
mkdir -p "$WEB_DIR" $OLD_DIRS

say "the Apache configuration"
[ ! -f "$CONF" ] || cp -p "$CONF" "$CONF.before"
cat > "$CONF" <<CONF
# $NAME: static pages at /$SLUG/, the old /$OLD/ and /$NAME/ redirecting there (deploy/setup.sh). Included
# from the :443 virtual host before the other sites' own proxies.
ProxyPass /$SLUG !
ProxyPass /$OLD !
ProxyPass /$NAME !
Alias /$SLUG $WEB_DIR
RedirectMatch permanent "^/($OLD|$NAME)(/.*)?\$" "/$SLUG\$2"
<Directory "$WEB_DIR">
	Options -Indexes
	AllowOverride None
	Require all granted
	AddType application/wasm .wasm
	# The module keeps its name from one version to the next: browsers ask whether it changed.
	<IfModule mod_headers.c>
		Header set Cache-Control "no-cache"
	</IfModule>
	<IfModule mod_deflate.c>
		AddOutputFilterByType DEFLATE application/wasm text/javascript application/javascript text/html
	</IfModule>
</Directory>
CONF

if ! grep -qF "Include $CONF" "$VHOST"; then
    cp -p "$VHOST" "$VHOST.before-$NAME.$STAMP"
    # Before the first other game's Include or the first ProxyPass, whichever comes first, so the
    # site's own `ProxyPass /` never sees /project-mobile; else just before the virtual host ends.
    line=$(grep -nE '^[[:space:]]*(Include /etc/apache2/[^ ]+\.conf|ProxyPass)' "$VHOST" | head -1 | cut -d: -f1)
    [ -n "$line" ] || line=$(grep -n '</VirtualHost>' "$VHOST" | head -1 | cut -d: -f1)
    [ -n "$line" ] || die "cannot tell where to include $CONF in $VHOST"
    sed -i "${line}i\\	Include $CONF" "$VHOST"
fi

a2enmod -q alias proxy >/dev/null
a2enmod -q headers deflate >/dev/null 2>&1 || true
if ! apache2ctl configtest; then
    echo "error: the Apache configuration does not check out; putting it back as it was" >&2
    [ -f "$VHOST.before-$NAME.$STAMP" ] && mv -f "$VHOST.before-$NAME.$STAMP" "$VHOST"
    if [ -f "$CONF.before" ]; then mv -f "$CONF.before" "$CONF"; else rm -f "$CONF"; fi
    exit 1
fi
systemctl reload apache2

say "set up: $NAME served at /$SLUG/"
