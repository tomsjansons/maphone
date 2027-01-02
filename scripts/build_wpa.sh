#!/bin/sh
# Build build/wpa_supplicant and build/wpa_cli: joining protected Wi-Fi networks.
#
# Usage: scripts/build_wpa.sh
#
# Also builds build/wpa/access_point, the same with the other side, for the emulator test.
#
# WPA2 and WPA3 with a password, nothing for companies (802.1X). Static, with only the
# needed parts of a small crypto library. Downloads three things once, and checks them.
set -eu
cd "$(dirname "$0")/.."
work=$PWD/build/wpa
mkdir -p "$work"

wpa=wpa_supplicant-2.11
wolf=wolfssl-5.9.6-stable
alpine=https://dl-cdn.alpinelinux.org/alpine/v3.23/main/armv7
fetch() { # URL FILE SHA256
	[ -e "$work/$2" ] || curl -sSfL -o "$work/$2" "$1"
	echo "$3  $work/$2" | sha256sum -c --quiet
}
fetch https://w1.fi/releases/$wpa.tar.gz $wpa.tar.gz \
	912ea06f74e30a8e36fbb68064d6cdff218d8d591db0fc5d75dee6c81ac7fc0a
# GitHub packs this one on demand, and may compress it differently one day. There is no
# other download, the release only has signatures. So check the archive inside.
[ -e "$work/$wolf.tar.gz" ] || curl -sSfL -o "$work/$wolf.tar.gz" \
	https://github.com/wolfSSL/wolfssl/archive/refs/tags/v5.9.6-stable.tar.gz
[ "$(gzip -dc "$work/$wolf.tar.gz" | sha256sum)" = \
	"98f250d6fdf379f1a831019a593f4a5951b714201f30c2e657f488cefbb8a918  -" ] ||
	{ echo "$wolf.tar.gz has the wrong content"; exit 1; }
fetch $alpine/libnl3-dev-3.11.0-r0.apk libnl3-dev.apk \
	56d4d7fe75786139f4e1196dc16f795a974d403f196727f5268e589056f523f9
fetch $alpine/libnl3-static-3.11.0-r0.apk libnl3-static.apk \
	260a33c7e794b0b65350d03d5c75b9f916b4e8e9d7ba6ff5575faf9379184fc1

cd "$work"
rm -rf "$wpa" "$wolf" nl obj include
mkdir nl obj include include/wolfssl
tar xzf $wpa.tar.gz
tar xzf $wolf.tar.gz
tar xzf libnl3-dev.apk -C nl 2>/dev/null
tar xzf libnl3-static.apk -C nl 2>/dev/null

# The library, without TLS. Only what the supplicant calls stays in the program.
: >include/wolfssl/options.h
cat >include/user_settings.h <<'END'
#define WOLFCRYPT_ONLY
#define SINGLE_THREADED
#define NO_FILESYSTEM
#define WOLFSSL_GETRANDOM
#define NO_MAIN_DRIVER
#define WOLFSSL_IGNORE_FILE_WARN
#define WC_RSA_BLINDING
#define NO_RSA
#define NO_DSA
#define WOLFSSL_SP_MATH_ALL
#define WOLFSSL_SP_INT_NEGATIVE
#define SP_INT_BITS 4096
#define WOLFSSL_PUBLIC_MP
#define TFM_TIMING_RESISTANT
#define ECC_TIMING_RESISTANT
#define HAVE_ECC
#define HAVE_ECC384
#define HAVE_COMP_KEY
#define WOLFSSL_VALIDATE_ECC_IMPORT
#define WOLFSSL_KEY_GEN
#define HAVE_FFDHE_3072
#define WOLFSSL_DH_EXTRA
#define WOLFSSL_SHA384
#define WOLFSSL_SHA512
#define WOLFSSL_CMAC
#define WOLFSSL_AES_DIRECT
#define WOLFSSL_AES_COUNTER
#define HAVE_AES_ECB
#define HAVE_AES_KEYWRAP
#define HAVE_HASHDRBG
#define HAVE_PWDBASED
#define WOLFSSL_MD4
#define NO_OLD_TLS
#define WOLFSSL_DES_ECB
#define WOLFSSL_CERT_GEN
#define WOLFSSL_CERT_REQ
#define HAVE_PKCS7
#define HAVE_X963_KDF
#define HAVE_HKDF
#define WOLFSSL_SMALL_STACK
END
cc="zig cc -target arm-linux-musleabihf -mcpu=cortex_a7 -Os -ffunction-sections -fdata-sections"
wolfflags="-DWOLFSSL_USER_SETTINGS -I$work/include -I$work/$wolf"
for f in aes arc4 asn cmac coding des3 dh ecc error hash hmac kdf logging md4 md5 memory misc \
	 pkcs7 pwdbased random sha sha256 sha512 signature sp_int wc_encrypt wc_port wolfmath; do
	echo "$f"
done | xargs -P "$(nproc)" -I{} $cc $wolfflags -c -o obj/{}.o $wolf/wolfcrypt/src/{}.c
$cc -Wall -Wextra -c -o obj/one_heap.o ../../src/one_heap.c
mkdir -p nl/lib
rm -f nl/lib/libwolfssl.a
zig ar rcs nl/lib/libwolfssl.a $(ls obj/*.o | grep -v one_heap)

cat >$wpa/wpa_supplicant/.config <<'END'
CONFIG_DRIVER_NL80211=y
CONFIG_LIBNL32=y
CONFIG_TLS=wolfssl
CONFIG_SAE=y
CONFIG_CTRL_IFACE=y
CONFIG_BACKEND=file
CONFIG_AUTOSCAN_EXPONENTIAL=y
CONFIG_NO_RANDOM_POOL=y
CONFIG_NO_ACCOUNTING=y
CONFIG_NO_CONFIG_WRITE=y
CONFIG_NO_CONFIG_BLOBS=y
CONFIG_IEEE80211W=y
CONFIG_WEP=
END
cd $wpa/wpa_supplicant
# In the environment, not as arguments: the makefile adds to them.
export CFLAGS="-MMD -w $wolfflags -I../src -I../src/utils -I$work/nl/usr/include/libnl3"
export LDFLAGS="$work/obj/one_heap.o -static -s -Wl,--gc-sections -L$work/nl/lib -L$work/nl/usr/lib"
build() { # PROGRAMS
	make -s -j"$(nproc)" CC="$cc" PKG_CONFIG=false "$@" >../make.log 2>&1 ||
		{ grep -m20 -i 'error\|undefined' ../make.log; exit 1; }
}
build wpa_supplicant wpa_cli
cp wpa_supplicant wpa_cli "$work/.."
echo CONFIG_AP=y >>.config
build wpa_supplicant
cp wpa_supplicant "$work/access_point"
ls -l "$work/../wpa_supplicant" "$work/../wpa_cli"
