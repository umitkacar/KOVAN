[KOVAN](../../README.md) / [Türkçe](README.md)

# Masa

Masa, bir tmux sunucusundaki tüm oturumları solda tek bir rayda, seçili paneli sağda canlı gösterir. İngilizce asıl sayfa: [The desk](../desk.md).

## Hangi masa?

| İstediğiniz | Komut | Not |
| --- | --- | --- |
| Bir sunucunun oturumları tek rayda, salt okunur | `kovan desk` | `-L` veya `-S` verilmezse `default` sunucu |
| Aynısı, sağda yazarak | `kovan desk --interactive` | Yalnız kişisel sunucuda; etkinlik akışının yönettiği sokette reddedilir |
| `kovan start` sunucusu | `kovan -L kovan desk` | |
| Rayı ekiplere göre sırala ve adlandır | `kovan desk --groups teams.toml` | Aşağıdaki grup dosyası |
| Birden çok makine tek rayda | `kovan desk --machines machines.toml` | [Makineler](machines.md) |

## Başlatma

- tmux **dışında** normal bir terminal; masa başka bir tmux istemcisinin içine girmez.
- Etkileşimli düzen için en az **60 sütun**; ray genişliğin üçte biridir (21–38 sütun).
- Aynı sunucuda sizin ikinci bir masanız açık olamaz.

Pencere başlığı sağdaki paneli adlandırır (ör. `KOVAN • Desk — studio / api-tests`). Başlatıcınız pencereyi başlıkla buluyorsa `KOVAN_DESK_TITLE='KOVAN • Teams'` ile sabit bir önek verin.

## Durumlar

| Kelime | Anlamı |
| --- | --- |
| ÇALIŞIYOR | Tur canlı |
| ARKA PLAN | Tur bitti, arka planda iş veya izleyici sürüyor |
| BEKLEMEDE | Hazır, yeni iş bekliyor |
| ASKIDA | Ajan devam etmek için bir yanıt veya başka bir görevin sonucunu bekliyor |
| ONAY BEKLİYOR | Bir izin istiyor |
| SİZİ BEKLİYOR | Bir yanıt, seçim veya onay istiyor; hangisi olduğu ekrandan kesin anlaşılmıyor |
| BİTTİ | Tur sonucu verdi |
| SHELL | Ajan değil, kabuk |

Dil `KOVAN_LANGUAGE=tr|en` ile ya da sistem diliyle seçilir ([README](../../README.md#language--dil)).

## Grup dosyası

Grup dosyası hiçbir şeyi yeniden adlandırmadan veya taşımadan rayı adlı ekiplere böler. Her grup bir `[[group]]` tablosudur: `name` (zorunlu, raydaki başlık), `session` (zorunlu, tmux oturum adı), `windows` (isteğe bağlı, pencere adları, gösterim sırasıyla).

```toml
[[group]]
name = "Tasarım"
session = "studio"
windows = ["design", "api"]

[[group]]
name = "Diğer"
session = "studio"
```
