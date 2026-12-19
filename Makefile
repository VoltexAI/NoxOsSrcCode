.PHONY: all linux windows os test smoke run-vm clean

all: linux windows os

linux:
	cargo build --release --workspace

windows:
	cargo build --release -p nox-vm --target x86_64-pc-windows-gnu
	mkdir -p dist
	cp -f target/x86_64-pc-windows-gnu/release/nox-vm.exe dist/nox-vm.exe

os: linux
	./os-builder/build-nox-os.sh

test:
	cargo test --workspace

smoke:
	./os-builder/tests/boot-smoke-test.sh

run-vm:
	./dist/nox-vm run --iso dist/nox-os.iso

run-headless:
	./dist/nox-vm run --kernel dist/vmlinuz-nox --initrd dist/initrd-nox.img --disk dist/nox-os.img --headless

clean:
	cargo clean
	rm -rf build dist
