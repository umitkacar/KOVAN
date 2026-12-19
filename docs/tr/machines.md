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
kovan machines machines.toml          # canlı envanter
kovan machines machines.toml --json
kovan desk --machines machines.toml   # en az 60 sütun
```

**F9** raya geçer, **/** arar, **Enter** seçer, **F10** terminale döner, rayda **q** kapatır.

## Rayda işaretler

- **Host** yerel, **External** SSH ile ulaşılan makinedir.
- **RO** yalnız izlenen (`input = true` olmayan) makineyi gösterir; o makinenin her panel satırı durum kelimesinden sonra **%** taşır, böylece yalnız izleyebildiğiniz bir satır yazabileceğiniz bir satırla karışmaz.
- Ulaşılamayan bir makine listede kalır ve "Bağlantı yok · son görülme …" gösterir (İngilizce arayüzde "No connection · last seen …"). Bağlantı koptuğunda masa tuşları kendiliğinden başka bir makineye yönlendirmez; mevcut bir satırı siz seçersiniz.

## iTerm2 (macOS)

`examples/iterm2-desk.py` masayı ayrı bir iTerm2 sekmesinde açar; ayrıntılar İngilizce sayfadaki "Open the rail in iTerm2" bölümündedir.

## SSH makinesi

Uzak makineye aynı KOVAN sürümünü kurun; `kovan` etkileşimsiz PATH üzerinde olsun ve çalışma alanı orada açık olsun. Parolasız (etkileşimsiz) giriş yapan güvenilir bir SSH takma adı kullanın:

```toml
[[machine]]
name = "build"
ssh = "build-box"
server = "kovan"
```

Sunucu adı verilmezse `kovan` kullanılır; yerel bir Unix soketi için `server` ya da `ssh` yerine `socket = "/mutlak/yol"` yazılır. SSH komutları toplu kipte çalışır; rayda parola sorulmaz.
