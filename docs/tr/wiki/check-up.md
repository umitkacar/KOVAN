# Kontrol ve dil

**KOVAN'ın ihtiyacı olan her şey yerinde mi?** Tek komut bakar ve bir şey eksikse ne yapacağınızı söyler.

## Deneyin

```sh
kovan doctor
kovan doctor --smoke
```

İlki kuruluma bakar: ona ait tmux, kabuğunuzdaki `kovan` sözünün bu kurulum olup olmadığı, terminal ve yalnızca bazı komutların kullandığı araçlar. İkincisi ayrıca kendine ait bir oturum başlatır, okur ve kapatır. Sizin oturumlarınıza dokunmaz.

| Sözcük | Anlamı |
| --- | --- |
| `pass` | Yerinde |
| `info`, `optional` | Bilmeniz iyi olur. KOVAN onsuz da çalışır |
| `fail` | Gerekli. Altındaki satır ne yapılacağını söyler |

Bir betik için: `kovan doctor --json` içinde `"ready": true` vardır; bir şey eksikse çıkış kodu 1 olur.

## Türkçe ve İngilizce

Sisteminizin dili Türkçeyse KOVAN Türkçe, değilse İngilizce konuşur. Seçmek için:

```sh
KOVAN_LANGUAGE=tr kovan
```

`kovan doctor` şimdilik yalnızca İngilizce yanıtlar. JSON, durumların adları ve başka programlara giden her şey iki dilde de aynıdır. Biri dili değiştirince betikleriniz bozulmaz.

## KOVAN neler yapabilir?

```sh
kovan settings
```

İki anahtar var; siz değiştirene kadar ikisi de yasak (`forbidden`). Her birine kimin karar verdiği de yazar. Bunlar, bir ajana kendi klasörünü ve dalını açabilecek sonraki bir sürüm için; bu sürüm bunu henüz yapmıyor. Bilgisayarın sahibi anahtarları kilitleyebilir. Bir depodaki hiçbir şey onları açamaz. [Ayarlar](../../cli.md#settings)

## Bende hangisi var?

`kovan --version` sürümü yazar; yayımlanmış bir sürümde hangi commit'ten derlendiğini de. Yeni sürüm eskisinin yanına kurulur ve açık oturumlar sürer. [Güncelleme](../install.md)

## Neyi yapmaz?

- **Onarmaz.** Yapılacak adımı söyler, adımı siz atarsınız.
- **Ağa bir şey sormaz,** hiçbir şey göndermez.
- **Ajanlarınızı denemez.** Claude Code ya da Codex'te oturum açık mı, bunu yalnızca onlar bilir.
- **Her sorunu bulmaz.** Ekrandaki bir ileti için [Sorun giderme](../troubleshooting.md) sayfası var.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Okuduğu: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.

| | |
| --- | --- |
| **Komutlar** | [`kovan doctor`](../cli.md) · [`kovan settings`](../cli.md#ayarlar) |
| **Ayarlar** | [`KOVAN_LANGUAGE`](../settings.md) · [`KOVAN_PREFIX`](../settings.md) · [`KOVAN_ARCHIVE_DIR`](../settings.md) · [`KOVAN_WORKTREES`](../settings.md) · [`KOVAN_LINKS`](../settings.md) |
| **Daha derine** | [KOVAN'ı kurun](../install.md) · [Sorun giderme](../troubleshooting.md) · [Native distribution](../../distribution.md) (İngilizce) |
| **Kodda** | [`src/doctor.rs`](../../../src/doctor.rs) · [`src/i18n.rs`](../../../src/i18n.rs) · [`src/mux/settings.rs`](../../../src/mux/settings.rs) · [`src/mux/settings/screen.rs`](../../../src/mux/settings/screen.rs) |
| **Kanıtlayan testler** | [`settings.sh`](../../../tests/settings.sh) · [`settings_screen.sh`](../../../tests/settings_screen.sh) · [`doctor.sh`](../../../tests/doctor.sh) · [`doctor-path.sh`](../../../tests/doctor-path.sh) · [`install.sh`](../../../tests/install.sh) · [`smoke.sh`](../../../tests/smoke.sh) · [`subcommand_help.rs`](../../../tests/subcommand_help.rs) |

[KOVAN haritası](README.md)

<!-- end -->
