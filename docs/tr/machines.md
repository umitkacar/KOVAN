[KOVAN](../../README.md) / [Türkçe](README.md)

# Makineler (SSH)

Makine masası yerel ve SSH uç noktalarını tek bir listede izler. Her `[[machine]]` girdisi varsayılan olarak yalnız izler; `input = true` yalnız yazmak istediğiniz kişisel bir uç nokta içindir. İngilizce asıl sayfa: [Live machine desk](../machines.md).

## Yerelde deneme

```sh
kovan -L desk-a start --detach studio
kovan -L desk-b start --detach studio
```

`machines.toml` (özel bir klasörde):

```toml
[[machine]]
name = "east"
server = "desk-a"
input = true

[[machine]]
name = "west"
server = "desk-b"
```

```sh
kovan machines machines.toml
kovan machines machines.toml --json
kovan desk --machines machines.toml
```

- `kovan machines machines.toml`: canlı envanter
- `kovan desk --machines machines.toml`: en az 60 sütun

**F9** raya geçer, **/** arar, **Enter** seçer, **F10** terminale döner, rayda **q** kapatır.

## Rayda işaretler

- **Host** yerel, **External** SSH ile ulaşılan makinedir.
- **RO** yalnız izlenen (`input = true` olmayan) makineyi gösterir; o makinenin her panel satırı durum kelimesinden sonra **%** taşır, böylece yalnız izleyebildiğiniz bir satır yazabileceğiniz bir satırla karışmaz.
- Ulaşılamayan bir makine listede kalır ve "Bağlantı yok · son görülme …" gösterir (İngilizce arayüzde "No connection · last seen …"). Bağlantı koptuğunda masa tuşları kendiliğinden başka bir makineye yönlendirmez; mevcut bir satırı siz seçersiniz.

## iTerm2 (macOS)

`examples/iterm2-desk.py` masayı ayrı bir iTerm2 sekmesinde açar; ayrıntılar İngilizce sayfadaki "Open the rail in iTerm2" bölümündedir.

## Akış bildirimleri

`kovan flow PROJE mail AD` komutu, ayarı değiştirmeden bildirimlerin sessize alındığı UTC saatlerini `quiet_window` alanında gösterir. Örneğin `[22, 7]` gece 22.00’den ertesi sabah 07.00’ye kadar geçerlidir. Aralık ayarlanmadığında veya `quiet AD 0 0` ile temizlendiğinde değer `null` olur. `quiet` ise bildirimlerin şu anda sessizde olup olmadığını gösterir.

## SSH makinesi

Uzak makineye aynı KOVAN sürümünü kurun; `kovan` etkileşimsiz PATH üzerinde olsun ve çalışma alanı orada açık olsun. Parolasız (etkileşimsiz) giriş yapan güvenilir bir SSH takma adı kullanın:

```toml
[[machine]]
name = "build"
ssh = "build-box"
server = "kovan"
```

Sunucu adı verilmezse `kovan` kullanılır; yerel bir Unix soketi için `server` ya da `ssh` yerine `socket = "/mutlak/yol"` yazılır. SSH komutları toplu kipte çalışır; rayda parola sorulmaz.

### Önce Ethernet, sonra Wi-Fi ve Tailscale

`ssh = "Mac-ts"` biçiminde tek bir takma ad kullanabilir veya **aynı makineye
ve aynı sunucuya** ulaşan güvenilir SSH yollarını öncelik sırasıyla yazabilirsiniz.

```toml
[[machine]]
name = "Mac"
ssh = ["Mac-ethernet", "Mac-wifi", "Mac-ts"]
```

Aynı bilgisayara giden bütün takma adlara SSH ayarınızda aynı `HostKeyAlias` değerini verin:

```
Host Mac-ethernet Mac-wifi Mac-ts
  HostKeyAlias my-mac
```

SSH böylece her yolda sunucu anahtarını `my-mac` için bildiği anahtarla karşılaştırır
ve başka bir bilgisayara çıkan takma adı reddeder. Bunun için SSH'nin sunucu anahtarı
denetimi açık olmalı: `StrictHostKeyChecking no` ile öbür bilgisayarı da kabul eder.
Etkileşimli bağlantı ve görev devri hedef bölmeyi ayrıca denetler. Flow'un bunu fark
etmesinin başka yolu yoktur.
SSH anahtarı yeni adla sakladığı için değişiklikten sonra bir kez elle bağlanın.

KOVAN verdiğiniz sırayı izler. Boş liste, boş takma ad ve yinelenen yol
kabul edilmez. SSH bağlantı süresi son yol için dört, diğerleri için iki saniyedir.
Masaüstü son başarılı yolu bellekte tutar. Daha öncelikli yolları en fazla
60 saniyede bir yeniden dener. Yeni bir süreç ilk takma addan başlar.

`kovan machines DOSYA` çıktısında örneğin `Mac · online via Mac-wifi` görünür.
`kovan machines DOSYA --json` çıktısında her makinenin `mode` alanı, `input = true` ise `interactive`, aksi hâlde `monitor` değerini alır. Bu izin, bağlantı durumundan bağımsızdır.
Yan panelde de seçilen yol gösterilir. JSON çıktısındaki `route` alanı yerel
veya çevrimdışı makinelerde `null` olur. Çevrimdışı makine için denenen
yollar ve her denemenin kısa hata açıklaması listelenir.

KOVAN yalnızca SSH 255 koduyla sonlandığında, standart çıktı boşken ve
bağlantı ya da ad çözümleme hatası kesin olarak tanındığında sıradaki yola
geçer. Kimlik doğrulama reddinde, belirsiz kopmalarda ve uzak komut hatalarında
durur. Birden çok yol varsa Flow, görev devri ve etkileşimli bağlantı önce
veri göndermeden `true` komutuyla bağlantıyı sınar. Asıl istek seçilen yola
bir kez gönderilir. Ardından bağlantı koparsa işlem yapmadan önce görev geçmişini inceleyin.
