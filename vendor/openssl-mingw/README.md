# OpenSSL para compilar Estudiar en Windows (MinGW-w64)

Bibliotecas estáticas de **OpenSSL 3.5.9** para `x86_64-w64-mingw32`. Las
necesita `rusqlite`/`libsqlite3-sys` con la feature `bundled-sqlcipher` cuando
se compila en Windows.

- `lib/liblibcrypto.a` y `lib/liblibssl.a`: copias de `libcrypto.a` y
  `libssl.a`. El nombre duplicado es intencionado: `libsqlite3-sys` pasa
  `-llibcrypto` en Windows, así que el enlazador busca `liblibcrypto.a`.
- `include/`: cabeceras de OpenSSL.

`scripts/build-native.ps1` apunta `OPENSSL_LIB_DIR` y `OPENSSL_INCLUDE_DIR` a
esta carpeta; no hace falta instalar OpenSSL en el sistema.

## Reconstruir

Con MinGW-w64 (por ejemplo `C:\mingw64`), Perl y `make` en PATH:

```sh
curl -LO https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz
tar xzf openssl-3.5.9.tar.gz
cd openssl-3.5.9
./Configure mingw64 no-shared no-tests no-docs no-apps no-asm \
  --prefix=/ruta/a/install --openssldir=/ruta/a/install/ssl
make -j4
make install
```

Después copia `install/lib64/libcrypto.a` e `install/lib64/libssl.a` a `lib/`
como `liblibcrypto.a` y `liblibssl.a`, y `install/include` a `include/`.
