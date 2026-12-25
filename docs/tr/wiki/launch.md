# Başlatma

**Bir klasörde, ilk göreviyle yeni bir ajan.** Bir şey başlamadan önce programı, klasörü ve görevi görür, Enter'a siz basarsınız.

## Deneyin

tmux dışındaki bir terminalden. İlki ücretsizdir, çünkü yalnızca bir kabuktur:

```sh
kovan launch shell "$PWD" "Etrafa bak"
kovan launch claude "$PWD" "README dosyasını oku ve neyin eksik olduğunu söyle"
```

**Enter** başlatır; **q** ve Enter başlatmaz. Tek başına `kovan`, oturumları tuşlarla seçtiğiniz ana ekranı açar. `kovan demo`, gerçek olmayan üç ajanı ağ olmadan gösterir.

Görevi yazmayabilirsiniz: ajan açılır ve sizi bekler. `--session`, oturuma bir ad verir.

```sh
kovan launch claude "$PWD" --session magaza
```

## Bir betikten

```sh
kovan launch claude "$PWD" "README dosyasını oku" --yes --wait --json
```

`--wait`, bir şey kesinleşene kadar yeni panele bakar:

| Çıkış kodu | Anlamı |
| ---: | --- |
| `0` | Başladı |
| `3` | Önce bir şey soruyor; örneğin klasöre güvenilip güvenilmeyeceğini |
| `4` | Hiçbir şey başlatılmadı |
| `124` | Süresinde anlaşılamadı; `--timeout-ms` yoksa 60 saniye |
| `1` | Sona erdi ya da KOVAN reddetti; satır nedenini söyler |

## Bir klasörde iki ajan

Birbirlerinin dosyalarının üstüne yazabilirler. Klasörde, içinde ya da üstünde zaten biri varsa önizleme sizi uyarır. `--yes` ile bu uyarıyı kimse okumaz; bu yüzden hiçbir şey başlamaz. `--shared`, bunu bilerek istediğinizi söyler.

## Neyi yapmaz?

- **Sizin yerinize izin vermez.** KOVAN, bir ajanın kendi sorularını atlamasını sağlayan bir seçeneği asla eklemez.
- **Uzun metin almaz.** Görev 1 ile 120 karakterdir; başında `-`, sonunda `;` olmaz. Uzun açıklamaları ajanın okuyacağı bir dosyaya yazın.
- **Sır saklamaz.** Görev metni, çalışan programların listesinde ve kabuğunuzun geçmişinde görünür. İçine parola yazmayın.
- **Başkasının yönettiği bir sunucuda çalışmaz.**
- **Oturum devretmez.** Yeni ajan, onu başka bir ajan başlatsa da kendi oturumuyla başlar. [Neler çıkarılır (İngilizce)](../../../SECURITY.md#the-session-of-an-agent)
- **Başladı, anladı demek değildir.** İlk yanıta bakın.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Açtığı: [Sunucu ve oturum](server.md). Terminallerinizin sahibi olan tmux sunucusu. Pencere kapansa da onlar yaşar.
- Beklediği: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.

| | |
| --- | --- |
| **Komutlar** | [`kovan home`](../cli.md#home) · [`kovan launch`](../cli.md) · [`kovan demo`](../cli.md#demo) |
| **Daha derine** | [Sıfırdan kurulum](../from-zero.md) · [İlk oturum](../getting-started.md) · [KOVAN'ı denemenin üç yolu](../examples.md) · [Görev başlatma ve çalışma alanını kurtarma](../workspace-recovery.md) |
| **Kodda** | [`src/mux/home.rs`](../../../src/mux/home.rs) · [`src/mux/home/fresh.rs`](../../../src/mux/home/fresh.rs) · [`src/mux/launch.rs`](../../../src/mux/launch.rs) · [`src/of_a_session.rs`](../../../src/of_a_session.rs) · [`src/sample.rs`](../../../src/sample.rs) |
| **Kanıtlayan testler** | [`launch.sh`](../../../tests/launch.sh) · [`launch_wait.sh`](../../../tests/launch_wait.sh) · [`launch_name.sh`](../../../tests/launch_name.sh) · [`launch_shared.sh`](../../../tests/launch_shared.sh) · [`folder_names.sh`](../../../tests/folder_names.sh) · [`of_a_session.sh`](../../../tests/of_a_session.sh) · [`groups.rs`](../../../tests/groups.rs) · [`demo.py`](../../../tests/demo.py) |

[KOVAN haritası](README.md)

<!-- end -->
