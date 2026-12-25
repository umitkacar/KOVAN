# Sunucu ve oturum

**Terminalleriniz, onları gösteren pencereye değil, bir tmux sunucusuna aittir.** Pencereyi kapatın, bağlantı kopsun, başka bir ekranda açın: ajanlar ve kabuklar çalışmayı sürdürür.

## Deneyin

```sh
kovan start --detach studio
kovan -L kovan -t studio list
kovan start studio
```

İlk satır bir oturumu göstermeden başlatır, ikincisi onu okur, üçüncüsü açar. **Ctrl-b d** oturumdan çıkar ve hiçbir şeyi sona erdirmez.

## Sözcükler

| Sözcük | Nedir? |
| --- | --- |
| Sunucu | Bütün oturumlarıyla tek bir tmux programı. KOVAN'ınkinin adı `kovan` |
| Oturum | Üzerindeki bir çalışma alanı; `studio` gibi bir adı vardır |
| Pencere | Oturumun bir ekranı; bir kenar çubuğu olur |
| Panel | Pencerenin içindeki tek terminal. Adresi `%0`, `%1` diye gider |

## Kimin sunucusu?

- **KOVAN'ın kendi sunucusu:** `kovan start`, `kovan` sunucusunu kullanır ve tmux ayarlarınızı okumaz; böylece her yerde aynı görünür.
- **Sizinki:** `-L AD` ya da `-S SOKET` ile KOVAN, zaten var olan sunucunuzda, kendi `tmux.conf` dosyanızla çalışır. `kovan open` oraya bir kenar çubuğu ekler, gerisine dokunmaz.
- **tmux dışında** komutlara hangisini istediğinizi söyleyin: `-L kovan`; birden çok oturum varsa `-t OTURUM`.

KOVAN, sürümü sabitlenmiş kaynaklardan derlenen kendi tmux'unu getirir. Sisteminizdeki daha eski bir tmux, örneğin Ubuntu 24.04'ünki, okunabilir.

## Neyi yapmaz?

- **Bilgisayarın yeniden başlamasını atlatamaz.** O zaman neyin geri geleceği [Kayıt noktası ve kurtarma](checkpoint.md) sayfasında.
- **Bir şey gizlemez.** Hesabınızı kullanabilen herkes sunucuya da bağlanabilir.
- **Aynı adlı bir oturumu devralmaz.** `main` zaten varsa ve onu KOVAN açmadıysa, `kovan start` bunu söyler ve durur.

<!-- made by scripts/docs-graph.py -->

## İlgili sayfalar

- Bunun üzerinde çalışan: [Kenar çubuğu](sidebar.md). Pencerenin solundaki liste: her ajan, durumu ve ona götüren tek tuş.
- Bunun üzerinde çalışan: [Ajan durumu](agent-state.md). Çalışıyor, sizi bekliyor, bitti, beklemede, kapalı ya da belirsiz; her zaman nedeniyle birlikte.
- Bunu okuyan: [Anlık görüntü](snapshot.md). Bir sunucunun bütün panelleri tek okumada, JSON olarak: kim, durumu, nedeni ve okunduğu an.
- Bunu açan: [Masa](desk.md). Solda bütün ajanlar, sağda tek canlı terminal; hiçbir panel yerinden oynamaz.
- Bunu açan: [Başlatma](launch.md). Bir klasörde, bir görevle yeni ajan. Bir şey başlamadan önce hepsini görürsünüz.
- Bunu saklayan: [Kayıt noktası ve kurtarma](checkpoint.md). Kendiliğinden kaydedilen düzen; sunucu kaybolunca geri gelir. Yalnızca kabuklar.
- Bunu okuyan: [Kontrol ve dil](check-up.md). Bu kurulum eksiksiz mi ve hangi dilde konuşuyor?

| | |
| --- | --- |
| **Komutlar** | [`kovan start`](../cli.md#start) |
| **Ayarlar** | [`XDG_STATE_HOME`](../settings.md) · [`XDG_RUNTIME_DIR`](../settings.md) · [`TMUX_TMPDIR`](../settings.md) · [`KOVAN_BUILD_ID`](../settings.md) · [`KOVAN_BUILD_REVISION`](../settings.md) · [`KOVAN_ASK_BY_PROGRAM`](../settings.md) |
| **Panel seçenekleri** | [`@kovan-session`](../settings.md#panel-seçenekleri) · [`@kovan-ending`](../settings.md#panel-seçenekleri) |
| **Daha derine** | [İlk oturum](../getting-started.md) · [Architecture](../../architecture.md) (İngilizce) |
| **Kodda** | [`src/main.rs`](../../../src/main.rs) · [`src/mux.rs`](../../../src/mux.rs) · [`src/mux/wire.rs`](../../../src/mux/wire.rs) |
| **Kanıtlayan testler** | [`start.sh`](../../../tests/start.sh) · [`slow_server.sh`](../../../tests/slow_server.sh) · [`plain_tmux.sh`](../../../tests/plain_tmux.sh) · [`core-links.sh`](../../../tests/core-links.sh) · [`targeting.rs`](../../../tests/targeting.rs) · [`target_conflict.rs`](../../../tests/target_conflict.rs) · [`non_utf8_args.rs`](../../../tests/non_utf8_args.rs) · [`wire.py`](../../../tests/wire.py) |

[KOVAN haritası](README.md)

<!-- end -->
