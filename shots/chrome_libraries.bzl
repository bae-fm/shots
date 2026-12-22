"""The pinned Chrome for Testing and the Debian libraries it loads on Linux on
x86-64, which the action that draws boards on Linux takes as inputs
(rules.bzl), so that the pictures depend on nothing of the machine that draws.

The libraries are packages of Debian 13 (trixie), the box's own release, each a
.deb from snapshot.debian.org, whose URL holds a date, so the bytes under a URL
never change. Chrome loads more from the system than these, such as glibc, which
a box has.
"""

# Package URL to its SHA-256, for amd64.
_PACKAGES = {
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/at-spi2-core/at-spi2-common_2.56.2-1+deb13u2_all.deb": "a2a7b53c9925ec33a471d56dd60f5effe35cece109ec4296cc8d98a1250213b4",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/f/fontconfig/fontconfig-config_2.15.0-2.3_amd64.deb": "0475c00d02660c07a15085051818625331bb502e053242106aaaa1f2ddb41225",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/alsa-lib/libasound2-data_1.2.14-1+deb13u1_all.deb": "04688afdff3769c0f685541daed7b2f6f0cb946799ddf1d5847ddf11fe245559",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/alsa-lib/libasound2t64_1.2.14-1+deb13u1_amd64.deb": "5495496142d57e5ad6d581ac5456ec3c87f872c109a2bfb815d154b673eebc67",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/at-spi2-core/libatk-bridge2.0-0t64_2.56.2-1+deb13u2_amd64.deb": "c0fe87ea1bdca2f938eaa8286af5ad38ecd15cf18c6cfb5961d7d46ac3192325",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/at-spi2-core/libatk1.0-0t64_2.56.2-1+deb13u2_amd64.deb": "24786bc90e3ff80c4d1d8bdb5ec18bb5f06df9081a5233eb080f3202fcf6a1c3",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/g/gcc-14/libatomic1_14.2.0-19_amd64.deb": "212b399aae2f7299203d261a57e49372e09565a9a5ea971905f94a3960366c05",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/at-spi2-core/libatspi2.0-0t64_2.56.2-1+deb13u2_amd64.deb": "65e9c9ecbd820fba2d04104cddd0bad33d256cbdfe0d1cb5365f10e363df2315",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/avahi/libavahi-client3_0.8-16_amd64.deb": "27df3f1c0190d13ec6d014c5515c2ec8e9a49d0983f48fc9e5756ee4e62d7e37",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/avahi/libavahi-common-data_0.8-16_amd64.deb": "a3c0cb1326ed60cbbef133c31af28759f7a922d886d001a138d52bbf0af908d6",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/a/avahi/libavahi-common3_0.8-16_amd64.deb": "fb092fc55f1c7f3db0ac64467f30ebae8145543570b8e99f17ce84cf1dd28bb6",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/u/util-linux/libblkid1_2.41.5-0+deb13u1_amd64.deb": "81535f3c2c0efc732965907c8749103a0a26377c761622c9ce39b4c92dcde52f",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/b/brotli/libbrotli1_1.1.0-2+deb13u1_amd64.deb": "db46824c60fee46aff3cc0be3e5f736bc606cae669b1fb17516a41e8073251a9",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libb/libbsd/libbsd0_0.12.2-2_amd64.deb": "e5a85986fa6bec3307ab1bc860736b478b331882bc45e17675a7bdf88eecb43a",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/b/bzip2/libbz2-1.0_1.0.8-6_amd64.deb": "cba4cda04244b5e481bb15524bc3c983a7d1b6f330013b9b381706a2fcb65310",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/c/cairo/libcairo2_1.18.4-1+b1_amd64.deb": "01390b049661e4cc8bd39cef78b41c2587d4035619d3b00d6c7846f43d80bbba",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libc/libcap2/libcap2_2.75-10+deb13u1+b3_amd64.deb": "89fc4d34fc7a28ad6f0fcd0c561ab253b9dedf6f77f5a000b47c276c8295bf67",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/e/e2fsprogs/libcom-err2_1.47.2-3+b12_amd64.deb": "bd43e020b8fed399db3eebf098111f10fba4c436fff99ccad72cc7e27c9764ec",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/c/cups/libcups2t64_2.4.10-3+deb13u2_amd64.deb": "278c57da32afceec1f406869e790b29f40c75b02bb8e512dd903d5a5264df9d2",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libd/libdatrie/libdatrie1_0.2.13-3+b1_amd64.deb": "339eb88f23d72b8f0b7b1aebcefbab6de600d97b88bc6222dd8aad11d2ca9051",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/d/dbus/libdbus-1-3_1.16.2-2_amd64.deb": "bbcb711daff7e104b5f80f9b05475b6142674bfe65518a36a56e96a91068a3f5",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libd/libdrm/libdrm-amdgpu1_2.4.124-2_amd64.deb": "c1d97a5e32e2bc68e833b8abeae026b6306198e87ee4396a7ffecd4779caefbf",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libd/libdrm/libdrm-common_2.4.124-2_all.deb": "9a8a6c65c165e9964f106fb4ac710959b5d33e0790227e3ab6b27c4742d1254a",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libd/libdrm/libdrm-intel1_2.4.124-2_amd64.deb": "188ab1fd74c838b3c8055d62107351e16a4bb7a25d39c30bbb9aac30ddd37238",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libd/libdrm/libdrm2_2.4.124-2_amd64.deb": "fe2276901c7cd7b8079de63072d37fe1cbeb4eb001a3bc1f1d662ad89aa0890e",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libe/libedit/libedit2_3.1-20250104-1_amd64.deb": "b002ea172b9c1e34a67bc497c523c67bb74c3f0a4e98113cb083990a1f1d3bfe",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/e/elfutils/libelf1t64_0.192-4_amd64.deb": "94497b7e17b6f574a0605b380d454e20d3f01a9c63b70c2a2263f679d30053e1",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/e/expat/libexpat1_2.9.0-1~deb13u1_amd64.deb": "feff874772cae904ae4d24e917b35664952bec4b4ae9100a4edda5a7fa746832",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libf/libffi/libffi8_3.4.8-2_amd64.deb": "0ebdc340de33333639c3c63874cd4b15ac2e83dfa1ef3053b7eefaf4919f4f68",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/f/fontconfig/libfontconfig1_2.15.0-2.3_amd64.deb": "7ae91ec59857cc8e375eb2bdd371a4a69daea38f7787d06d474a847867d852b1",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/f/freetype/libfreetype6_2.13.3+dfsg-1+deb13u2_amd64.deb": "b57a449c874f2cc126a48149daa27b8d1a8935fbf1609ccfe28ca1610d00ee29",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/f/fribidi/libfribidi0_1.0.16-1_amd64.deb": "f8c35ec8606d0843bd3cf020c6cfa39ddfe717ec58ed826b5855ba9927eb0d55",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/m/mesa/libgbm1_25.0.7-2+deb13u1_amd64.deb": "31fb6d76b9ceaf13848fa617df53f85f62626b4fe7464a93811c720af6d5f2dd",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/g/glib2.0/libglib2.0-0t64_2.84.4-3~deb13u5_amd64.deb": "e2baf92c57d1db1753e5781a61450d9a01e7833c7bd2dfe87776a6811c11ecc2",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/g/gmp/libgmp10_6.3.0+dfsg-3_amd64.deb": "d0d0265eb01770f17afd0f7c8c0622f80479dcfbbe13653a0debeec61464e622",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/g/gnutls28/libgnutls30t64_3.8.9-3+deb13u4_amd64.deb": "18a8bdfd91c7e3bcb01719d55a2b56849c7160b34f1f52b1c4fdfdd41bf1352b",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/g/graphite2/libgraphite2-3_1.3.14-2+deb13u1_amd64.deb": "1769ba3ed3c1fc75b7fbe02678e32aa24391205813eceef4e1e3500015d12ee3",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/k/krb5/libgssapi-krb5-2_1.21.3-5+deb13u1_amd64.deb": "30847c1fde4240567d7ed3aeab4f655dd591203758b857e85e824045aae70299",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/h/harfbuzz/libharfbuzz0b_10.2.0-1+deb13u1_amd64.deb": "932165b933e5eb633293afe984a983ebe89cb27c923ce7208626f1da6c0c7941",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/n/nettle/libhogweed6t64_3.10.1-1_amd64.deb": "b059ed155115ac09da295322de48ee1ed58ef5fa45edcc9e12ff0e94636ef25f",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libi/libidn2/libidn2-0_2.3.8-2_amd64.deb": "90b039bcdc4578f8e1c4935adf8dbb525e36a164deefdbbb8c45bac347d48278",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/k/krb5/libk5crypto3_1.21.3-5+deb13u1_amd64.deb": "7da07ee674b47f1f0be7cc89317c25310086a1f1761217d0f72e6ae2c5a69b84",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/k/keyutils/libkeyutils1_1.6.3-6_amd64.deb": "0b11ad17be0300b63ad4eeb4c6450fed24d34b7b740f23e5363dcb29ee6d5eba",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/k/krb5/libkrb5-3_1.21.3-5+deb13u1_amd64.deb": "47d71d6a7f2e59b9bae5f89602397594805113b95889ad18fa703cd53abafc97",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/k/krb5/libkrb5support0_1.21.3-5+deb13u1_amd64.deb": "3a0acd8b37955c0e102c756b52c97df2a31f67b96453c35dab70df218d309117",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/l/llvm-toolchain-19/libllvm19_19.1.7-3+b1_amd64.deb": "db0d614d61345ca710fb73e75105f1ec6e38898fa7b3aa99fa7eb7d8b0a11d57",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/x/xz-utils/liblzma5_5.8.1-1+deb13u2_amd64.deb": "b38acab30f295bf1066a6632e31cbd0a1980f2924b38040cda131d5dea5384ec",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libm/libmd/libmd0_1.1.0-2+b1_amd64.deb": "7244ec3839b61fac0c1884fe08aaa040f26e8f1f35f1f5d3482eacefd30d1b44",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/u/util-linux/libmount1_2.41.5-0+deb13u1_amd64.deb": "6d00f45f2e80e078e906e3eedecd3ba6913e39fef49bff361ee583f17f00ec05",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/n/nettle/libnettle8t64_3.10.1-1_amd64.deb": "1b03d4a9cd9c8143ba50fe6396f36937e901a317d492d179f4596862c1731cfe",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/n/nspr/libnspr4_4.36-1_amd64.deb": "87fc2039ee89cff2b8010fa9535706b1def40031acfc52bf12197dcb3cb7b064",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/n/nss/libnss3_3.110-1+deb13u5_amd64.deb": "7059839165c39e734ff59c712fde83ef5ea01328872819dfbabd1c08e75f3116",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/p/p11-kit/libp11-kit0_0.25.5-3_amd64.deb": "784bf2063e166c8bc851a32623b74ebd85c499043a9d57c5bbd64fa63447f45a",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/p/pango1.0/libpango-1.0-0_1.56.3-1_amd64.deb": "4fa38472696d2ddb10bfc9a4692a9446e8478fdb1f48c769a609fc9fec3adfc5",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libp/libpciaccess/libpciaccess0_0.17-3+b3_amd64.deb": "d9a0091071635a84e837051e4813005ac445071731becea28fba4d9806df5252",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/p/pcre2/libpcre2-8-0_10.46-1~deb13u3_amd64.deb": "e226f661d918f04daf38cdbc4806b7ed7d6ef95c7eb0ade692fc350e31970040",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/p/pixman/libpixman-1-0_0.44.0-3_amd64.deb": "3862c87596f6b4b60fc916395fd69aa10af28a875a8e5c081a8cf30ddd120bd6",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libp/libpng1.6/libpng16-16t64_1.6.48-1+deb13u6_amd64.deb": "0f8034d1c2547760430c81e8d87e5d6acd533a3493c80cf76dbecd0343b6773c",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libs/libselinux/libselinux1_3.8.1-1_amd64.deb": "68bb8d32bd8d6d7d2f5952a169db03d1484b46ae1e52abccdec42a19dccea5d5",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/l/lm-sensors/libsensors-config_3.6.2-2_all.deb": "3056da80c7d963af795dab480ab6f6f4b154ad4ac39f522dc52d17c834fea253",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/l/lm-sensors/libsensors5_3.6.2-2_amd64.deb": "f0a994a6d7cfa695dea5343d0d1ba7eed796c0ad920c7282998b95f60049c4f6",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/s/sqlite3/libsqlite3-0_3.46.1-7+deb13u2_amd64.deb": "0a459adaffd901109f7811ab65f58e7a957b4907d05539cf3d1184efdcde0468",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/s/systemd/libsystemd0_257.13-1~deb13u1_amd64.deb": "ab0d4127b5e46e6f8c015a1db15a62ba9ae274cdefa150083adf90ada0600ea1",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libt/libtasn1-6/libtasn1-6_4.20.0-2+deb13u1_amd64.deb": "23fec6e06583ce2bad9b2c04c9b485e90440e259b1abf8677cd80d3ce60831ad",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libt/libthai/libthai-data_0.1.29-2_all.deb": "fd38d40602834d510a29140bd27fd48485105e834f03dccab1c02e2edaa794dd",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libt/libthai/libthai0_0.1.29-2+b1_amd64.deb": "e6364c07aeeffe9a95f267061d9df168e48e9dc9126c3b40e19dc829f67702a7",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/n/ncurses/libtinfo6_6.5+20250216-2_amd64.deb": "8b9f6a7983e9418564e48a627518de4c03917b56efe68d7f3e93bd8fffa1cc10",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/s/systemd/libudev1_257.13-1~deb13u1_amd64.deb": "5d41c284f5a93b05bc7d648b61a02dd2bb9ff05b2261ad1a8b7d96044a0cfa88",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libu/libunistring/libunistring5_1.3-2_amd64.deb": "6dd3490bef06ea1096f32d10766b7e016cf579bfae8451d1b7df15ce05b8aa46",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/w/wayland/libwayland-server0_1.23.1-3_amd64.deb": "2967212bd582e0dffca443fdc44f4c660e7368d41f7ee3a7f6314e0c3abfe9ea",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libx11/libx11-6_1.8.12-1_amd64.deb": "b5a3fd3bf8c8fd0364bfb9bea00dcba7fc301229bd02dded084632d31f5b0fb3",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libx11/libx11-data_1.8.12-1_all.deb": "c54f87069888f80ba4da586da6147d74c7598ccdd8b90906dbc4271fa414c738",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libx11/libx11-xcb1_1.8.12-1_amd64.deb": "e05f94d21a932fba5b09b9b13d99df776b155d3bc792c0e294451df9ffe1ba25",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxau/libxau6_1.0.11-1_amd64.deb": "689a9f0e0ba3e2c65431f864871e303ee904de69dd28abfc462663fae030227f",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-dri3-0_1.17.0-2+b1_amd64.deb": "f446d42fb5fcebbb3e347368ba83616769fdb271d85b2f49048e337f3163d267",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-present0_1.17.0-2+b1_amd64.deb": "db95ea4630c55bd7f3281cb60ccf75b1627ef2f4399e1939f8f6161e584a92fb",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-randr0_1.17.0-2+b1_amd64.deb": "f5d9fe5fdf797918f81f0abf6cfd4270bd54659540cddb4da709ab7154523214",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-render0_1.17.0-2+b1_amd64.deb": "7f6e36978e0f70a590fbad4042a692c70b50ca7cbcdc53fa7e9d9ab87933acc6",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-shm0_1.17.0-2+b1_amd64.deb": "d1777a813f484e89f3dcaadd1d5f2b1a13e9313b6bf70eded16d8ce743208fef",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-sync1_1.17.0-2+b1_amd64.deb": "0ce4770ed1505be9ddc6473045e4662d062aff2f3077ee684265f01cfb543559",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb-xfixes0_1.17.0-2+b1_amd64.deb": "f9c1aafc18bf9e4662e34bbaf3bb00f1f4e8c2fc1dd786fdfb6cb9cb6c64fae7",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcb/libxcb1_1.17.0-2+b1_amd64.deb": "5c222a72d11b866447da31693254f738430726e3e065a384e82687b2fd2f978b",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxcomposite/libxcomposite1_0.4.6-1_amd64.deb": "20e3c1d9b2135f0c8c4246a9fd26a51a57d5850c3b36ecc173c45d6be7328af3",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxdamage/libxdamage1_1.1.6-1+b2_amd64.deb": "e51e43f23f3befbc1f9408271f4df6773d37caece9ce7e1f38abade382f7fbf7",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxdmcp/libxdmcp6_1.1.5-1_amd64.deb": "0740dc760916b2008b45417a42a8fd7dd5de370fb57d31373f15034cda8acf0b",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxext/libxext6_1.3.4-1+b3_amd64.deb": "fc618ec40465e5ce48622606299cb47833efc3fb235ba15543b81f850722f443",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxfixes/libxfixes3_6.0.0-2+b4_amd64.deb": "3fdd95d86d8e9d63e11f52070935c8f9f912c36aa3b17338d969f7685f3ed4fb",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxi/libxi6_1.8.2-1_amd64.deb": "093d0903f35bb7a9f6815180ee040e6951fecf9b66c128cd72f064710210606e",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxkbcommon/libxkbcommon0_1.7.0-2_amd64.deb": "f75ee544f55acc6a271debfab3ea4ae0458afc89d81cfe1a71137e07d4895b86",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxml2/libxml2_2.12.7+dfsg+really2.9.14-2.1+deb13u3_amd64.deb": "e0c6b63ce4602a036a526f60fe5e6c1586710688058d98fc1001b9b3147b7efd",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxrandr/libxrandr2_1.5.4-1+b3_amd64.deb": "11e3490de93a8bbee3daba719cb8e1325a26fb3c125525c34bdcb7deb05eb9b2",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxrender/libxrender1_0.9.12-1_amd64.deb": "9d042dfd5e613be1e02e6ddd0c5c4adef19c5eb08f6db838c2eba672c496dca4",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libx/libxshmfence/libxshmfence1_1.3.3-1_amd64.deb": "7b339e9e5b2349723d35af4df89bcc7aa456bbdf8ba1754358f9b44c3fe1f964",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/z/z3/libz3-4_4.13.3-1_amd64.deb": "71383373523ef62d47eccf660cf6535c3febcbb3f88e54cb7a43124014b57359",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/libz/libzstd/libzstd1_1.5.7+dfsg-1_amd64.deb": "2f6a2aeacfc925eba8b00ac9139bc4bfccf8cacb09eb93de067074b26948eef9",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/m/mesa/mesa-libgallium_25.0.7-2+deb13u1_amd64.deb": "3e610f29321cdcc61337c86e6b4031ff60f0c9915fe19e6a862ac06480620ff4",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/x/xkeyboard-config/xkb-data_2.42-1_all.deb": "196ff18533382f64e057ea49df2bb486bd4275a4cc0917361edb560b8756dada",
    "https://snapshot.debian.org/archive/debian/20261201T000000Z/pool/main/z/zlib/zlib1g_1.3.dfsg+really1.3.1-1+deb13u1_amd64.deb": "8c27c342230503b73dfde629642c3b352e87b554e06d60cf58772f236a305ceb",
}

# Where the libraries of a Debian package for amd64 go.
_LIBRARIES = "usr/lib/x86_64-linux-gnu"

def _chrome_libraries_impl(rctx):
    # Bazel unpacks a .deb into its control and data archives, which two
    # packages would overwrite in one folder, so each unpacks on its own.
    for index, (url, sha256) in enumerate(_PACKAGES.items()):
        package = "package-%d" % index
        rctx.download_and_extract(url = url, sha256 = sha256, type = "deb", output = package)
        rctx.extract(package + "/data.tar.xz")
        rctx.delete(package)
    rctx.file("BUILD.bazel", """filegroup(
    name = "libraries",
    srcs = glob(["%s/**"]),
    visibility = ["//visibility:public"],
)
""" % _LIBRARIES)

chrome_libraries = repository_rule(
    implementation = _chrome_libraries_impl,
    doc = "The shared libraries that Chrome loads, in one tree.",
)
