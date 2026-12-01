# Discord Cleanup

A Discord bot that automatically cleans messages in selected channels — by age and/or by count. Two interchangeable implementations live in this repository; pick one.
Bot Discord, który automatycznie czyści wiadomości na wybranych kanałach — według wieku i/lub liczby. W repozytorium są dwie zamienne implementacje; wybierz jedną.

| | [`python/`](python/) | [`rust/`](rust/) |
|---|---|---|
| Stack | Python 3.15, discord.py | Rust, serenity |
| Image / obraz | `python:3.15-slim` | static binary on `alpine` |
| RAM (idle) | tens of MB / dziesiątki MB | ~5 MB |
| Commands & behavior / komendy | identical / identyczne | identical / identyczne |

Both read the **same** `data/config.json`, so you can switch versions at any time without losing settings. Run **only one at a time** (same token).
Obie wersje czytają **ten sam** `data/config.json`, więc można przełączać się w każdej chwili bez utraty ustawień. Uruchamiaj **tylko jedną naraz** (ten sam token).

## Choosing a version / Wybór wersji

```bash
cp .env.example .env          # set DISCORD_TOKEN / wpisz DISCORD_TOKEN

docker compose --profile rust   up -d --build    # Rust
docker compose --profile python up -d --build    # Python

docker compose --profile rust logs -f            # logs / logi
docker compose --profile rust down               # stop
```

To make a choice permanent, set `COMPOSE_PROFILES=rust` (or `python`) in `.env` — then plain `docker compose up -d --build` is enough.
Żeby wybór był na stałe, ustaw w `.env` `COMPOSE_PROFILES=rust` (lub `python`) — wtedy wystarczy `docker compose up -d --build`.

Switching / Przełączanie: `docker compose --profile python down`, then / potem `docker compose --profile rust up -d --build`.

## Documentation / Dokumentacja

Setup of the Discord application, commands and configuration (EN + PL): [python/README.md](python/README.md) · [rust/README.md](rust/README.md). Both describe the same commands (`@bot set`, `unset`, `status`, `admin`, `vip`, `lang`, `help`).
