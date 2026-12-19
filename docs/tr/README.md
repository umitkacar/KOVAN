# KOVAN: Türkçe hızlı başlangıç

KOVAN, tmux üzerinde çalışan kodlama ajanlarını (Claude, Codex ve diğerleri) tek bir yan panelden izlemenizi ve yönetmenizi sağlar.

## Dil

```sh
export KOVAN_LANGUAGE=tr   # Türkçe arayüz
export KOVAN_LANGUAGE=en   # İngilizce arayüz
```

Ayar yoksa sistem dili kullanılır: `LC_ALL`, `LC_MESSAGES` veya `LANG` Türkçeyse (`tr_TR.UTF-8` gibi) arayüz Türkçe açılır.

## Kurulum (Ubuntu ve macOS)

```sh
curl -fsSL https://raw.githubusercontent.com/umitkacar/KOVAN/main/install.sh | sh
kovan doctor
kovan demo
```

Ayrıntılar İngilizce belgelerde: [kurulum](../install.md), [ilk oturum](../getting-started.md), [klavye](../keyboard.md), [masa](../desk.md), [SSH ve makineler](../machines.md).

## Panelde durum kelimeleri

| Kelime | Anlamı |
| --- | --- |
| ÇALIŞIYOR | Ajan şu an bir tur yürütüyor |
| BOŞTA | Ajan hazır, yeni iş bekliyor |
| ARKA PLAN | Tur bitti, arka planda iş sürüyor |
| BEKLİYOR | Onay veya seçim bekliyor |
| BİTTİ | Tur sonucu verdi |

Makine listesinde **RO** yalnız izlenen bir makineyi gösterir; o makinenin satırları durum kelimesinden sonra **%** taşır.
