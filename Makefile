# make          tests the program and puts a Windows release into dist/windows
# make release  the same, but without the tests
# make test     only runs the tests

.DEFAULT_GOAL := dist

# Keep downloads and temporary files off drive C.
export CARGO_HOME := $(CURDIR)/target/cargo-home
export TMP := $(CURDIR)/.tmp
export TEMP := $(TMP)
export TMPDIR := $(TMP)

TARGET := x86_64-pc-windows-msvc
PROGRAM := ntruplus-vault.exe

# Static linking lets the program run without installing anything else. The second flag
# removes paths that contain your user name.
RELEASE_FLAGS := -C target-feature=+crt-static --remap-path-prefix=$$(rustc --print sysroot)=rust

.PHONY: dist release test

dist: test
	$(MAKE) release

release:
	mkdir -p .tmp
	RUSTFLAGS="$(RELEASE_FLAGS)" cargo build --release --locked --target $(TARGET)
	mkdir -p dist/windows
	cp target/$(TARGET)/release/$(PROGRAM) LICENSE-NTRUPLUS dist/windows/

test:
	mkdir -p .tmp
	cargo test --locked
