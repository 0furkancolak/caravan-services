<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Caravan Services logosu">

<h1>Caravan Services</h1>

Projenizin servislerini tek dosyadan, doğru sırayla başlatan, loglarını bir arada gösteren ve çıkarken hepsini kapatan araç.

[Web sitesi](https://caravan-services.nafru.com/) | [İndirme](https://github.com/0furkancolak/caravan-services/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | Türkçe | [Deutsch](README.de.md)

[![Son sürüm](https://img.shields.io/github/v/release/0furkancolak/caravan-services?label=s%C3%BCr%C3%BCm)](https://github.com/0furkancolak/caravan-services/releases/latest)
[![CI durumu](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/caravan-services/actions/workflows/ci.yml)
[![Lisans: Apache-2.0](https://img.shields.io/badge/lisans-Apache--2.0-blue)](LICENSE)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/ekran-koyu.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/ekran.png">
  <img src="docs/ekran.png" alt="Caravan Services penceresi: durum, sağlık, port, CPU ve bellek bilgileriyle dokuz servis, sağda api servisinin ayrıntıları, altta logu">
</picture>

## Dört terminal ve doğru sıra

Önce veritabanı, sonra göç komutu, sonra API, en son ön yüz. Birini erken başlatırsanız bağlantı hatası verir. Akşam hepsini tek tek kapatırsınız, unuttuğunuz servis ertesi sabah portunu hâlâ tutar.

Caravan Services sırayı bir dosyadan okur, her servisin gerçekten hazır olmasını bekler ve logları tek ekranda toplar. Çıktığınızda başlattığı her şeyi alt süreçleriyle birlikte kapatır. Komutlar doğrudan bilgisayarınızda çalışır, imaj gerekmez. Yalıtım istiyorsanız Docker Compose daha uygundur.

## Özellikler

- **Servis hazır olana kadar bekler.** Port açılır, yerel bir adres yanıt verir ya da göç gibi tek seferlik bir iş biter.
- **Gerektiğinde yeniden başlatır.** Hatadan sonra, izlenen dosyalar değişince ya da servise bağımlı olanlarla birlikte.
- **Yalnızca bir kısmını başlatabilir.** `--only api`, `api` servisini ve ihtiyaç duyduklarını başlatır. `--group` aynı işi bir grup için yapar.
- **Portu tutanın adını yazar.** `port 5432 is already in use by postgres (process 812)`.
- **Her servisin ne kullandığını gösterir.** Durum, sağlık, port, çalışma süresi, alt süreçlerle birlikte CPU ve bellek.
- **Yeni ayarları durmadan okur.** Değişmeyen servisler çalışmaya devam eder.
- **Üç görünümü vardır.** Terminal ekranı, boru ve CI için düz satırlar, log filtresi olan bir pencere.
- **İstenirse log saklar.** `--log-dir logs` her servis için bir dosya da yazar.

## Kurulum

Bütün paketler pencereyi de içerir.

### macOS

[Homebrew](https://brew.sh) ile. Mac paketi Apple Silicon ve Intel işlemcide çalışır.

```sh
brew install --cask 0furkancolak/tap/caravan-services
```

### Windows

[Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install caravan-services
```

### Kurulum dosyaları

[Son sürümün sayfasında](https://github.com/0furkancolak/caravan-services/releases/latest) Mac için `.dmg`, Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`, diğer Linux sistemleri için `.tar.gz` bulunur. Mac paketi imzalı ve Apple onaylıdır. Windows dosyası imzasızdır, bu yüzden Windows açılışta uyarır.

### Kaynaktan derleme

Güncel kararlı Rust (1.101 ile denendi) gerekir:

```sh
git clone https://github.com/0furkancolak/caravan-services
cd caravan-services
cargo install --path . --locked                  # yalnızca terminal
cargo install --path . --locked --features gui   # pencereyle birlikte
```

Linux'ta pencere için gereken paketler [ayrıntılı kullanım sayfasındadır](docs/usage.tr.md#kurulum-ayrıntıları).

## Hızlı başlangıç

Servisler `caravan-services.toml` dosyasında tanımlanır:

```toml
[services.db]
command = "postgres -D data"
ready_port = 5432

[services.migrate]
command = "npm run migrate"
once = true
depends_on = ["db"]

[services.api]
command = "npm run dev"
ready_http = "http://127.0.0.1:3000/health"
restart = "on-failure"
depends_on = ["migrate"]
```

```sh
caravan-services init         # örnek dosya yazar, var olanın üzerine yazmaz
caravan-services check        # dosyayı denetler ve başlatma sırasını gösterir
caravan-services              # her şeyi başlatır
caravan-services --only api   # api servisini ve bağımlılıklarını başlatır
caravan-services --gui        # aynısı pencerede
```

Terminal ekranında `r` seçili servisi yeniden başlatır, `s` durdurur veya başlatır, `a` bütün logları birlikte gösterir, `R` dosyayı yeniden okur, `q` her şeyi kapatıp çıkar. Pencerede aynı işler düğme ve tuşlarla yapılır. Çift tıklamayla açılan uygulama önce dosyayı sorar, "Start" düğmesine basılmadan hiçbir komut çalışmaz.

## Sınırlar

- **Servisin yazdığı çıktı, gizli değerler dahil, olduğu gibi görünür.** Programın kendisi komutları ve ortam değerlerini göstermez.
- Program `SIGKILL` ile öldürülürse servisler geride kalır, Windows'ta kalmaz. `setsid` gibi yollarla süreç grubundan ayrılan süreç kapatılmaz.
- Bir servis bağımlılarıyla birlikte yeniden başlatılınca ona bağlı `once` işleri yeniden çalışır. Bu yüzden yinelenmeye uygun olmaları gerekir.
- `SIGTERM` sinyalini dikkate almayan bir konteyner, `docker run` öldürüldükten sonra da çalışabilir. `docker run --rm --init` işe yarar.
- Hazır olma denetimi yalnızca yerel adreslere yapılır, HTTPS desteklenmez.
- macOS 27.3 üzerinde, Apple M4 ile denendi. Paketlenmiş uygulamanın kurulumu, gerçek bir tarayıcının açılması, gerçek bir Intel Mac ve eski macOS sürümleri denenmedi.
- **Windows'ta henüz kimse elle kullanmadı**, orada Docker ile de denenmedi. Windows'ta komutlar tek satır olmalıdır.
- Windows'ta bir servisin kendisinin açtığı tarayıcı, o servisle birlikte kapanır. Konsol penceresi kapatılırsa servislerin durması için yaklaşık beş saniye kalır, `q` ve `Ctrl+C` ile böyle bir sınır yoktur.
- Pencerenin bugünkü görünümü Linux'ta denenmedi. Wayland ve gerçek ekran kartı da denenmedi.

[Sınırların tamamı](docs/usage.tr.md#sınırlar)

## Belgeler

- [Ayrıntılı kullanım](docs/usage.tr.md): dosyanın bütün alanları, bütün tuşlar, çıkış kodları, çalışma biçimi ve bütün sınırlar
- [Değişiklikler](CHANGELOG.md) (İngilizce)

## Katkı

Hatalar ve öneriler için [issue sayfasını](https://github.com/0furkancolak/caravan-services/issues) kullanabilirsiniz. Testleri `cargo test` çalıştırır. Güvenlik sorunları herkese açık issue olarak yazılmamalıdır. Özel bildirimin yolu [SECURITY.md](SECURITY.md) dosyasındadır.

## Destek

Caravan Services işinize yarıyorsa [GitHub Sponsors](https://github.com/sponsors/nafrucom) üzerinden destek olabilirsiniz. Destek olsanız da olmasanız da bütün özellikler ücretsiz kalır. Diğer konular için [Nafru iletişim sayfasını](https://nafru.com/tr/iletisim) kullanabilirsiniz.

## Lisans

[Apache-2.0](LICENSE). Programın içindeki yazılımların lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır.
