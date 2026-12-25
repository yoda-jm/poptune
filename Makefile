.PHONY: test build
build:
	cargo build --release
	npm run build
test: build
	cargo test --release
	npm test
