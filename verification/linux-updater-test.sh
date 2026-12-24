#!/bin/bash
# Local HTTPS updater test for the Linux AppImage updater (run as root inside WSL Ubuntu).
# It serves a fake GitHub release over HTTPS with a local CA, then proves:
#   1. --update-check finds the newer tag (v1.0.1)
#   2. a release without an AppImage asset is refused with a clear message
#   2b. a release with no checksum in the notes (and no .sha256 asset) is refused
#   3. a bad SHA-256 in the release notes is refused and the installed AppImage is unchanged
#   4. a good SHA-256 in the release notes of a release that has only the two binaries replaces
#      the running AppImage, keeps the executable bit, keeps a backup during the swap, the
#      helper removes the backup and the new file runs (reports 1.0.1)
#   4b. a legacy release with a .sha256 asset and no notes hash is still accepted and installs
#      from that checksum asset
#   5. APPIMAGE unset and a read-only folder (run as nobody) give plain manual instructions
#   6. APPIMAGE_EXTRACT_AND_RUN=1 is handled safely
# The original /etc/hosts and CA store are restored at the end.
set -u
T=/root/syn-upd-test
SRC=/root/syn-src
APP=/root/syn-appimage
BIN=$SRC/target/release/synapsis
(cd $SRC && /root/.cargo/bin/cargo build --release --offline > /tmp/upd-build0.log 2>&1) || { echo "BASE BUILD FAILED"; tail -5 /tmp/upd-build0.log; exit 1; }
mkdir -p /root/syn-verify
DRV=/root/syn-verify/synapsis-1.0.0-drv
cp $BIN $DRV || { echo "DRIVER COPY FAILED"; exit 1; }
chmod 755 $DRV
echo "== build a v1.0.1 test AppImage"
sed -i 's/^version = "1.0.0"/version = "1.0.1"/' $SRC/Cargo.toml
(cd $SRC && /root/.cargo/bin/cargo build --release --offline > /tmp/upd-build.log 2>&1) || { echo "BUILD FAILED"; tail -5 /tmp/upd-build.log; exit 1; }
sed -i 's/^version = "1.0.1"/version = "1.0.0"/' $SRC/Cargo.toml
rm -rf $T; mkdir -p $T/appdir $T/server/repos/fyzenon/synapsis/releases $T/server/fyzenon/synapsis/releases/download/v1.0.1 $T/live $T/ro
cp -a $APP/Synapsis.AppDir/. $T/appdir/
cp $SRC/target/release/synapsis $T/appdir/usr/bin/synapsis
chmod +x $T/appdir/AppRun $T/appdir/usr/bin/synapsis
(cd $T && mksquashfs appdir test.squashfs -root-owned -noappend -comp xz > /dev/null 2>&1)
cat $APP/runtime-x86_64 $T/test.squashfs > $T/server/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage
cp $DRV $BIN   # keep the v1.0.0 binary for the other Linux tests
NEW=$T/server/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage
NEWSHA=$(sha256sum $NEW | awk '{print $1}')
NEWSIZE=$(stat -c%s $NEW)
printf 'MZfakeexe' > $T/server/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe
EXESHA=$(sha256sum $T/server/fyzenon/synapsis/releases/download/v1.0.1/synapsis.exe | awk '{print $1}')
BASE=https://github.com/fyzenon/synapsis/releases/download/v1.0.1
# Release files are only the two binaries; the SHA-256 hashes are at the bottom of the notes.
BODY="test release\n\n\`synapsis.exe\` SHA-256: \`$EXESHA\` (14382080 bytes)\n\`synapsis-1.0.1-x86_64.AppImage\` SHA-256: \`$NEWSHA\` ($NEWSIZE bytes)"
cat > $T/server/latest.json <<EOF
{"tag_name":"v1.0.1","body":"$BODY","assets":[
 {"name":"synapsis.exe","browser_download_url":"$BASE/synapsis.exe","size":14382080},
 {"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"$BASE/synapsis-1.0.1-x86_64.AppImage","size":$NEWSIZE}]}
EOF
cat > $T/server/latest-winonly.json <<EOF
{"tag_name":"v1.0.1","body":"windows only\n\n\`synapsis.exe\` SHA-256: \`$EXESHA\` (14382080 bytes)","assets":[
 {"name":"synapsis.exe","browser_download_url":"$BASE/synapsis.exe","size":14382080}]}
EOF
cat > $T/server/latest-nohash.json <<EOF
{"tag_name":"v1.0.1","body":"no checksum here","assets":[
 {"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"$BASE/synapsis-1.0.1-x86_64.AppImage","size":$NEWSIZE}]}
EOF
printf '%s  synapsis-1.0.1-x86_64.AppImage\n' "$NEWSHA" > $T/server/fyzenon/synapsis/releases/download/v1.0.1/synapsis-1.0.1-x86_64.AppImage.sha256
cat > $T/server/latest-legacy.json <<EOF
{"tag_name":"v1.0.1","body":"legacy release with a .sha256 asset","assets":[
 {"name":"synapsis-1.0.1-x86_64.AppImage","browser_download_url":"$BASE/synapsis-1.0.1-x86_64.AppImage","size":$NEWSIZE},
 {"name":"synapsis-1.0.1-x86_64.AppImage.sha256","browser_download_url":"$BASE/synapsis-1.0.1-x86_64.AppImage.sha256","size":90}]}
EOF
echo "new asset: $(stat -c%s $NEW) bytes sha256 $NEWSHA"
echo "driver: $($DRV --version)"

echo "== local CA + HTTPS server on 127.0.0.1:443"
openssl req -x509 -newkey rsa:2048 -nodes -keyout $T/ca.key -out $T/ca.crt -days 2 -subj "/CN=Synapsis Test CA" > /dev/null 2>&1
cat > $T/san.cnf <<EOF
[req]
distinguished_name=dn
[dn]
[ext]
subjectAltName=DNS:api.github.com,DNS:github.com
EOF
openssl req -newkey rsa:2048 -nodes -keyout $T/server.key -out $T/server.csr -subj "/CN=github.com" > /dev/null 2>&1
openssl x509 -req -in $T/server.csr -CA $T/ca.crt -CAkey $T/ca.key -CAcreateserial -out $T/server.crt -days 2 -extfile $T/san.cnf -extensions ext > /dev/null 2>&1
cp $T/ca.crt /usr/local/share/ca-certificates/syn-test-ca.crt
update-ca-certificates > /dev/null 2>&1
cp /etc/hosts $T/hosts.bak
printf '127.0.0.1 api.github.com\n127.0.0.1 github.com\n' >> /etc/hosts
cat > $T/server.py <<'EOF'
import http.server, ssl, os
ROOT = "/root/syn-upd-test/server"
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        p = self.path.split('?')[0]
        if p == "/repos/fyzenon/synapsis/releases/latest":
            fp = ROOT + "/latest.json"
        else:
            fp = ROOT + p
        if not os.path.isfile(fp):
            self.send_response(404); self.end_headers(); return
        data = open(fp, 'rb').read()
        self.send_response(200); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)
httpd = http.server.HTTPServer(("127.0.0.1", 443), H)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain("/root/syn-upd-test/server.crt", "/root/syn-upd-test/server.key")
httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
httpd.serve_forever()
EOF
python3 $T/server.py > $T/server.log 2>&1 &
SRV=$!
sleep 1
PASS=0; FAIL=0
ok() { echo "PASS: $1"; PASS=$((PASS+1)); }
bad() { echo "FAIL: $1"; FAIL=$((FAIL+1)); }

echo "== 1. check finds v1.0.1"
OUT=$($DRV --update-check 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "Update available: v1.0.1" && echo "$OUT" | grep -q "synapsis-1.0.1-x86_64.AppImage" && ok "update check finds the newer tag and the AppImage asset" || bad "update check"

echo "== 2. release without AppImage asset is refused clearly"
cp $T/server/latest.json $T/latest.keep
cp $T/server/latest-winonly.json $T/server/latest.json
OUT=$($DRV --update-check 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "no Linux AppImage asset" && ok "missing AppImage asset reported clearly" || bad "missing AppImage message"
cp $T/latest.keep $T/server/latest.json

echo "== 2b. release with no checksum (no notes hash, no .sha256 asset) is refused"
cp $T/server/latest-nohash.json $T/server/latest.json
OUT=$($DRV --update-check 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "no SHA-256 checksum" && echo "$OUT" | grep -q "release notes" && ok "missing checksum in release notes reported clearly" || bad "missing checksum message"
cp $T/latest.keep $T/server/latest.json

echo "== 3. bad SHA-256 in the release notes is refused and the file is unchanged"
LIVE=$T/live/synapsis-1.0.0-x86_64.AppImage
cp $APP/synapsis-1.0.0-x86_64.AppImage $LIVE
BEFORE=$(sha256sum $LIVE | awk '{print $1}')
cp $T/server/latest.json $T/latest.hashkeep
sed -i "s/$NEWSHA/0000000000000000000000000000000000000000000000000000000000000000/" $T/server/latest.json
OUT=$(APPIMAGE=$LIVE timeout 60 $DRV --update-install 2>&1); echo "$OUT" | tail -1
AFTER=$(sha256sum $LIVE | awk '{print $1}')
if echo "$OUT" | grep -q "SHA-256 mismatch" && [ "$BEFORE" = "$AFTER" ] && [ ! -e "$LIVE.old" ]; then ok "SHA-256 mismatch refused, installed AppImage unchanged"; else bad "bad SHA refusal"; fi
cp $T/latest.hashkeep $T/server/latest.json

echo "== 4. good SHA in release notes (no .sha256 asset): swap, executable bit, backup removed, new file runs"
OUT=$(APPIMAGE=$LIVE timeout 60 $DRV --update-install 2>&1); echo "$OUT" | tail -1
sleep 2
NOW=$(sha256sum $LIVE | awk '{print $1}')
[ "$NOW" = "$NEWSHA" ] && ok "installed AppImage replaced with the download verified from the release notes hash" || bad "swap sha ($NOW != $NEWSHA)"
[ -x "$LIVE" ] && ok "executable bit kept on the replaced AppImage" || bad "executable bit"
[ ! -e "$LIVE.old" ] && ok "backup removed by the restart helper after the swap" || bad "backup left behind"
VER=$(APPIMAGE_EXTRACT_AND_RUN=1 $LIVE --version 2>&1 | tail -1)
echo "new file reports: $VER"
echo "$VER" | grep -q "1.0.1" && ok "new AppImage runs and reports 1.0.1" || bad "new file version"

echo "== 4b. legacy release with a .sha256 asset and no notes hash: check and install"
cp $T/server/latest-legacy.json $T/server/latest.json
OUT=$($DRV --update-check 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "Update available: v1.0.1" && ok "legacy .sha256 asset release still accepted" || bad "legacy .sha256 release"
mkdir -p $T/live3
LIVE3=$T/live3/synapsis-1.0.0-x86_64.AppImage
cp $APP/synapsis-1.0.0-x86_64.AppImage $LIVE3
OUT=$(APPIMAGE=$LIVE3 timeout 60 $DRV --update-install 2>&1); echo "$OUT" | tail -1
sleep 2
NOW3=$(sha256sum $LIVE3 | awk '{print $1}')
if [ "$NOW3" = "$NEWSHA" ] && [ -x "$LIVE3" ] && [ ! -e "$LIVE3.old" ] && echo "$OUT" | grep -q "SHA-256 verified ($NEWSHA)"; then ok "legacy .sha256 asset install verified from the asset, swapped, backup removed"; else bad "legacy .sha256 install"; fi
cp $T/latest.keep $T/server/latest.json

echo "== 5. APPIMAGE unset and read-only folder"
OUT=$(env -u APPIMAGE timeout 60 $DRV --update-install 2>&1); echo "$OUT" | tail -1
echo "$OUT" | grep -q "not running from an AppImage" && echo "$OUT" | grep -q "Download the new AppImage" && ok "APPIMAGE unset gives plain manual instruction" || bad "no APPIMAGE message"
RODIR=/tmp/syn-ro-test
rm -rf $RODIR; mkdir -p $RODIR
RO=$RODIR/synapsis-1.0.0-x86_64.AppImage
cp $APP/synapsis-1.0.0-x86_64.AppImage $RO; chmod 755 $RO; cp $DRV /tmp/syn-drv; chmod 755 /tmp/syn-drv; chmod 555 $RODIR
BEFORE0=$(sha256sum $RO | awk '{print $1}')
OUT=$(su -s /bin/sh nobody -c "APPIMAGE=$RO /tmp/syn-drv --update-install" 2>&1); echo "$OUT" | tail -1
INSHA=$(sha256sum $RO 2>/dev/null | awk '{print $1}')
chmod 755 $RODIR; rm -rf $RODIR /tmp/syn-drv
if echo "$OUT" | grep -q "replace the file by hand\|replace it by hand" && [ "$INSHA" = "$BEFORE0" ]; then ok "read-only folder refused with manual instruction, file unchanged"; else bad "read-only folder message"; fi

echo "== 6. APPIMAGE_EXTRACT_AND_RUN=1 handled safely"
mkdir -p $T/live2
LIVE2=$T/live2/synapsis-1.0.0-x86_64.AppImage
cp $APP/synapsis-1.0.0-x86_64.AppImage $LIVE2
OUT=$(APPIMAGE=$LIVE2 APPIMAGE_EXTRACT_AND_RUN=1 timeout 60 $DRV --update-install 2>&1); echo "$OUT" | tail -1
sleep 2
NOW2=$(sha256sum $LIVE2 | awk '{print $1}')
if [ "$NOW2" = "$NEWSHA" ] && [ -x "$LIVE2" ] && echo "$OUT" | grep -q "APPIMAGE_EXTRACT_AND_RUN"; then ok "APPIMAGE_EXTRACT_AND_RUN run: file on disk replaced safely, executable, env noted"; else bad "extract-and-run swap"; fi

echo "== cleanup"
kill $SRV 2>/dev/null
cp $T/hosts.bak /etc/hosts
rm -f /usr/local/share/ca-certificates/syn-test-ca.crt
update-ca-certificates > /dev/null 2>&1
echo "RESULT: $PASS passed, $FAIL failed"
cd / && rm -rf $T
exit $FAIL
