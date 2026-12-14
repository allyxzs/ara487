# ARA 487 — Bateria

.PHONY: build test demo scan serve grafico assets check clean

build:
	cargo build --release

test:
	cargo test

demo: build
	./bin/ara487 demo

scan: build
	./bin/ara487 scan

serve: build
	./bin/ara487 serve

grafico: build
	./bin/ara487 grafico assets/grafico.svg

assets:
	python3 tools/make_assets.py

check: test grafico
	./bin/ara487 grafico /tmp/grafico-487.svg
	diff assets/grafico.svg /tmp/grafico-487.svg

clean:
	cargo clean
