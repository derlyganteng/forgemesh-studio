#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"; cd "$ROOT"
SDK="${ANDROID_SDK_ROOT:-/usr/local/android-sdk}"
BT="$SDK/build-tools/35.0.0"
ANDROID_JAR="$SDK/platforms/android-35/android.jar"
NDK="${ANDROID_NDK_HOME:-$SDK/ndk/27.2.12479018}"
LLVM_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
CLANG="$LLVM_BIN/aarch64-linux-android24-clang"
STRIP="$LLVM_BIN/llvm-strip"
NM="$LLVM_BIN/llvm-nm"
READELF="$LLVM_BIN/llvm-readelf"

BUILD="$ROOT/apk_build"
OUT_APK="$BUILD/ForgeMeshStudio-v3.0.0-wgpu-arm64-v8a.apk"

rm -rf "$BUILD"
mkdir -p "$BUILD"/{res_flat,gen,classes,dex,apk_stage/lib/arm64-v8a}

echo "[1/7] Running Rust Gauntlet & Naga WGSL Shader Validation Tests..."
cargo test --workspace

echo "[2/7] Building Rust wgpu staticlib for aarch64-linux-android..."
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG" \
  cargo build --release --target aarch64-linux-android -p forgemesh-android

echo "[3/7] Linking & Stripping 16KB-aligned libforgemesh_android.so (wgpu Vulkan + GLES)..."
SO="$BUILD/apk_stage/lib/arm64-v8a/libforgemesh_android.so"
"$CLANG" -shared -O2 \
  -Wl,-z,max-page-size=16384 \
  "$ROOT/android/jni_bridge.c" \
  -Wl,--whole-archive "$ROOT/target/aarch64-linux-android/release/libforgemesh_android.a" -Wl,--no-whole-archive \
  -landroid -llog -lm -ldl -lEGL -lGLESv3 \
  -o "$SO"
"$STRIP" --strip-unneeded "$SO"

echo "Verifying 16KB ELF LOAD alignment & JNI exports..."
"$READELF" -l "$SO" | grep LOAD | head -n 4
JNI_COUNT=$("$NM" -D "$SO" | grep -c "Java_com_forgemesh_studio_NativeBridge_")
echo "Exported JNI symbols: $JNI_COUNT"
test "$JNI_COUNT" -ge 30

echo "[4/7] Compiling Android resources with aapt2..."
"$BT/aapt2" compile --dir "$ROOT/android/app/src/main/res" -o "$BUILD/res_flat/res.zip"
"$BT/aapt2" link \
  -I "$ANDROID_JAR" \
  --manifest "$ROOT/android/app/src/main/AndroidManifest.xml" \
  --java "$BUILD/gen" \
  --min-sdk-version 24 \
  --target-sdk-version 35 \
  -o "$BUILD/base.apk" \
  "$BUILD/res_flat/res.zip"

echo "[5/7] Compiling Java & Dexing with javac + d8..."
javac --release 11 \
  -classpath "$ANDROID_JAR" \
  -d "$BUILD/classes" \
  "$BUILD/gen/com/forgemesh/studio/R.java" \
  "$ROOT/android/app/src/main/java/com/forgemesh/studio/"*.java

"$BT/d8" --min-api 24 --lib "$ANDROID_JAR" --output "$BUILD/dex" \
  $(find "$BUILD/classes" -name "*.class")

echo "[6/7] Packaging & 16KB-aligning APK..."
python3 - "$BUILD" << 'PY'
import os, shutil, sys, zipfile
b = sys.argv[1]
unsigned = os.path.join(b, "unsigned.apk")
shutil.copy2(os.path.join(b, "base.apk"), unsigned)
with zipfile.ZipFile(unsigned, "a") as zf:
    zf.write(os.path.join(b, "dex/classes.dex"), "classes.dex", compress_type=zipfile.ZIP_DEFLATED)
    zf.write(os.path.join(b, "apk_stage/lib/arm64-v8a/libforgemesh_android.so"),
             "lib/arm64-v8a/libforgemesh_android.so", compress_type=zipfile.ZIP_STORED)
PY

"$BT/zipalign" -f -P 16 4 "$BUILD/unsigned.apk" "$BUILD/aligned.apk"
"$BT/zipalign" -c -P 16 4 "$BUILD/aligned.apk"

echo "[7/7] Signing & verifying APK..."
mkdir -p "$ROOT/signing"
KEYSTORE="$ROOT/signing/forgemesh-release.jks"
if [ ! -f "$KEYSTORE" ]; then
  keytool -genkeypair -noprompt -keystore "$KEYSTORE" \
    -storepass forgemesh123 -keypass forgemesh123 \
    -alias forgemesh -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=ForgeMesh Studio, O=ForgeMesh, C=ID"
fi

"$BT/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass pass:forgemesh123 \
  --key-pass pass:forgemesh123 \
  --out "$OUT_APK" \
  "$BUILD/aligned.apk"

"$BT/apksigner" verify --verbose "$OUT_APK"
ls -lh "$OUT_APK"
