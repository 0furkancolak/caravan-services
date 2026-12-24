# caravan-services

Projenin servislerini birlikte çalıştırır. Servisleri bir TOML dosyasından okur, bağımlılık sırasıyla başlatır, loglarını tek terminal ekranında gösterir ve çıkarken başlattığı süreç gruplarının hepsini kapatır.

## Çalıştırma

Rust kurulu bir makinede:

```sh
cargo run --locked -- example/caravan-services.toml
```

Örnek dosya `python3` kullanır ve 15432 portunu açar. `cargo install --path .` ile kurduktan sonra, `caravan-services.toml` dosyasının bulunduğu dizinde yalnızca `caravan-services` yazabilirsiniz.

```text
┌ Services ──────────────────┐┌ api ─────────────────────────────────────┐
│running  db                 ││-- started, process 3844                  │
│running  api                ││dev request 1                             │
│running  web                ││dev request 2                             │
└────────────────────────────┘└──────────────────────────────────────────┘
 ↑/↓ select   r restart   PgUp/PgDn/←/→ scroll   End follow   q quit
```

| Tuş | İşlev |
| --- | --- |
| `↑` `↓` veya `k` `j` | Servis seçer |
| `r` | Seçili servisi yeniden başlatır |
| `PgUp` `PgDn` | Logu sayfa sayfa kaydırır |
| `←` `→` | Uzun satırları yana kaydırır |
| `End` | Logun sonuna döner ve yeni satırları izler |
| `q` veya `Ctrl-C` | Servisleri kapatıp çıkar, ikinci basış beklemeden öldürür |

Terminal yoksa (boru, CI) ya da `--plain` verilirse loglar satır satır yazılır:

```text
db  | -- started, process 3453
db  | -- ready on port 15432
api | -- started, process 3457
api | dev request 1
```

## Yapılandırma

```toml
[services.db]
command = "postgres -D data"
ready_port = 5432

[services.api]
command = "npm run dev"
directory = "backend"
environment = { MODE = "dev" }
depends_on = ["db"]
```

| Alan | Anlamı | Varsayılan |
| --- | --- | --- |
| `command` | `/bin/sh -c` ile çalışan komut | zorunlu |
| `directory` | Çalışma dizini, TOML dosyasının dizinine göre | TOML dosyasının dizini |
| `environment` | Mevcut ortama eklenen değişkenler, değerler tırnaklı metin | boş |
| `depends_on` | Önce hazır olması gereken servisler | boş |
| `ready_port` | Bağlantı kabul edince servisi hazır sayan yerel TCP portu, her serviste farklı | yok |
| `ready_timeout_secs` | Portun açılması için tanınan süre (1-3600) | 30 |
| `stop_timeout_secs` | Kapanma isteğinden zorla öldürmeye kadar geçen süre (1-3600) | 5 |

## Nasıl çalışır

- **Sıra:** Bağımlılıklar hazır olunca servis başlar. `ready_port` yoksa servis başladığı anda hazır sayılır. Döngü varsa hiçbir servis başlamaz ve döngü gösterilir: `dependency cycle: a -> b -> a`.
- **Süreçler:** Her servis kendi süreç grubunda çalışır. Kapanışta gruba `SIGTERM`, süre dolunca `SIGKILL` gönderilir. Bağımlı servisler, bağımlı oldukları servislerden önce kapanır. Ana süreç kendiliğinden biterse arkada bıraktığı alt süreçler de kapatılır.
- **Çıkış:** Aynı kapanış `q`, `Ctrl-C`, `SIGTERM`, `SIGHUP`, `SIGQUIT` ile, terminal penceresi kapanınca ve hata durumunda yapılır.
- **Hata:** Ekranda bir servis hata verirse diğerleri çalışmaya devam eder, servisi `r` ile yeniden başlatabilirsiniz. Düz çıktıda ilk hata bütün servisleri kapatır.
- **Çıkış kodu:** Başarıda ve kullanıcı isteğiyle kapanışta 0, yapılandırma veya servis hatasında 1, yanlış argümanda 2. Ekrandan çıkarken hatalı durumda servis varsa kod yine 1 olur.
- **Loglar:** Servis başına son 2000 satır bellekte tutulur, 4096 bayttan uzun satırlar bölünür. Program yetişemezse servis yazarken bekler, bellek büyümez.

## Sınırlar

- macOS'ta çalıştırma **denenmedi**. Geliştirme ve testler Linux'ta yapıldı. macOS (Apple Silicon) hedefi için yalnızca derleyici ve clippy denetimi yapıldı.
- Windows desteklenmez.
- Program `SIGKILL` ile öldürülürse kapanış kodu çalışamaz ve servisler geride kalır.
- `setsid` gibi yollarla süreç grubundan ayrılan süreçler izlenmez ve kapatılmaz. Servisler ön planda çalışmalıdır, kendini arka plana atan bir komut bitmiş sayılır.
- Sahipsiz süreçleri toplamayan bir init ile çalışan konteynerlerde ölü alt süreçler yaşıyor görünür. Kapanış bu durumda uzar ve hata bildirilebilir.
- `ready_port` olmayan bir hazırlık işinin (örneğin veritabanı göçü) bitmesi beklenmez, bağımlı servis hemen başlar.
- Yeniden başlatma yalnızca seçili servisi etkiler, ona bağımlı servisler çalışmaya devam eder. Çöken servis kendiliğinden yeniden başlatılmaz.
- Hazır olma denetimi yalnızca yerel TCP portuna bağlanır, HTTP yanıtına bakmaz.
- Servislerin standart girdisi kapalıdır, klavye bekleyen komutlar çalışmaz.
- Loglar diske yazılmaz, renkleri kaldırılır ve satır sonu gelmeden gösterilmez. Çıktısı terminal olmayınca tamponlayan programların logları gecikebilir.
- Servisin kendi yazdığı gizli değerler gizlenmez. Program ortam değişkenlerini ve komutları ekrana yazmaz, yapılandırma hataları da ortam değerlerini içermez, yalnızca satırı ve alanı gösterir.
- En fazla 64 servis ve 1 MiB yapılandırma dosyası kabul edilir.
