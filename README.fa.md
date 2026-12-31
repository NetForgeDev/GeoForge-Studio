<div dir="rtl" align="center">
  <img src="apps/studio/app-icon.svg" alt="لوگوی GeoForge Studio" width="104" height="104" />
  <h1>GeoForge Studio</h1>
  <p><strong>استودیوی جامع، سریع و چندپلتفرمی GeoIP برای ویندوز، لینوکس، مک و اندروید — با موتور Zero-Copy زبان Rust، پشتیبانی از همه دیتابیس‌ها و APIهای قابل تنظیم، تولیدکننده قوانین فایروال و هاب آپدیت هفتگی.</strong></p>

  <p>
    <a href="README.md">🇬🇧 English</a> ·
    <a href="README.fa.md"><strong>🇮🇷 فارسی (Persian)</strong></a>
  </p>

  <p>
    <img src="https://img.shields.io/badge/Version-v1.3.6-0284c7?style=flat-square" alt="نسخه" />
    <img src="https://img.shields.io/badge/Rust-Zero--Copy%20Mmap-orange?style=flat-square&logo=rust" alt="Rust" />
    <img src="https://img.shields.io/badge/Tauri-v2%20Desktop%20%2B%20Android-24C8DB?style=flat-square&logo=tauri" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Svelte-5%20%2B%20Tailwind%20v4-FF3E00?style=flat-square&logo=svelte" alt="Svelte 5" />
    <img src="https://img.shields.io/badge/License-Custom%20Source--Available-64748b?style=flat-square" alt="لایسنس" />
  </p>
</div>

<div dir="rtl">

---

## ✨ امکانات کلیدی

- **موتور دیتابیس آفلاین Zero-Copy (`geo-db`):**
  - خواننده بومی و فوق‌سریع **GeoForge V3 Columnar** (`GFR4`/`GFR6`/`GFC3`/`GFI3`) با `memmap2` (جستجو در مقیاس میکروثانیه با حداقل مصرف RAM) + پشتیبانی کامل از **جستجوی معکوس (`*.idx.bin`)**.
  - پشتیبانی کامل از **MaxMind MMDB (`.mmdb`)** (شامل GeoLite2، GeoIP2، DB-IP و IPinfo).
  - خواننده خالص Rust برای فایل‌های باینری **IP2Location (`.bin`)** (نسخه‌های DB1 تا DB26 برای IPv4 و IPv6).
  - خواننده هوشمند **CSV / TSV / CIDR** با تشخیص خودکار ستون‌ها (حتی فایل‌های بدون هدر مانند `sapics/ip-location-db`) به همراه جستجوی معکوس.
- **موتور جامع APIهای قابل تنظیم (`geo-api`):**
  - اتصال به **هر سرویس API دلخواه** از طریق الگوی URL (`{ip}`, `{token}`)، متدهای `GET`/`POST`، انواع احراز هویت (Path / Query / Header / Bearer / Basic)، پراکسی اختصاصی، Batch بومی و نگاشت مسیرهای **JSONPath**.
  - پروفایل‌های آماده: **ipwho.is**، **IP-API.com**، **IPinfo.io**، **IPGeolocation.io** و **MaxMind GeoIP2 Web** (به همراه دکمه قالب آماده **+ GeoForge Worker** در تب APIها).
  - موتور داخلی **DNS چندپروتکلی** (**DNS مستقیم سیستم**، **UDP/TCP ساده**، **DoT رمزنگاری‌شده پورت 853** و **DoH استاندارد RFC 8484 / JSON**) با امکان عبور از پروکسی سراسری، انتخاب اولویت IPv4/IPv6 و تست زنده DNS.
- **مقایسه هم‌زمان منابع و پردازش انبوه:**
  - جستجوی موازی روی چند دیتابیس آفلاین و API آنلاین هم‌زمان با مقایسه دقت و سرعت پاسخ (میکروثانیه در برابر میلی‌ثانیه).
  - استخراج خودکار IP و دامنه از فایل‌های لاگ و خروجی آنی در فرمت‌های **CSV** و **JSON**.
- **جستجوی معکوس و تولیدکننده قوانین فایروال (`geo-exporter`):**
  - تبدیل آنی رنج‌های IP یک کشور، ASN، ISP، استان، منطقه زمانی یا شهر به قوانین آماده **MikroTik Address-List**، **Nginx (`allow`/`deny`)**، **iptables/ip6tables**، **nftables**، **Sing-box Rule-Set JSON**، CSV یا JSON.
- **سرور داخلی Local HTTP API (نسخه دسکتاپ):**
  - انتشار دیتابیس‌های آفلاین روی سیستم یا شبکه داخلی (`127.0.0.1` / `0.0.0.0`) با اندپوینت‌های هم‌فرمت با GeoForge (`GET /<ip>`، `POST /batch`، `GET /reverse`، `GET /health`)، توکن اختیاری، CORS، اجرای خودکار و شمارنده زنده درخواست‌ها.
- **هاب دیتابیس و آپدیتر خودکار هفتگی (`geo-updater`):**
  - بررسی آخرین ریلیز هفتگی پروژه **[NetForgeDev/GeoForge](https://github.com/NetForgeDev/GeoForge)** (نسخه‌های Global و Iran) با **انتخاب ماژولار ستون‌ها** (امکان حذف ماژول `City` یا ایندکس‌های `*.idx.bin` برای صرفه‌جویی در فضای دیسک).
  - دانلود مستقیم دیتابیس‌های عمومی **DB-IP Lite**، **sapics/ip-location-db** و **IP2Location LITE**.
- **تجربه کاربری مدرن و کراس‌پلتفرم:**
  - **۵ تم اختصاصی:** Midnight، **True OLED (`#000000`)**، Nordic، Emerald و Daylight.
  - **تایپوگرافی استاندارد و پرچم‌های گرافیکی:** فونت‌های متن‌باز آفلاین **Inter** (انگلیسی) و **Vazirmatn** (فارسی) با لایسنس SIL OFL-1.1 به همراه پرچم‌های SVG رنگی همه کشورها (`flag-icons`).
  - **حالت پرتابل و نصبی:** قرار دادن یک فایل خالی `portable.flag` کنار فایل اجرایی دسکتاپ، برنامه را به صورت کامل در حالت پرتابل اجرا می‌کند.
  - **اعلان آپدیت مینیمال و بی‌مزاحمت:** بررسی خودکار و بی‌صدای نسخه جدید هنگام اجرا و نمایش یک نشانگر کوچک در نوار بالا.

---

## 📥 راهنمای نصب به تفکیک سیستم‌عامل

آخرین نسخه متناسب با سیستم‌عامل خود را از بخش **[GitHub Releases](https://github.com/NetForgeDev/GeoForge-Studio/releases)** دانلود کنید:

### 🪟 ویندوز (Windows 10 / 11 — 64-bit)
- **نسخه نصبی (`.msi` یا `.exe`):** فایل نصبی را اجرا کنید. تنظیمات و دیتابیس‌ها در مسیر `%APPDATA%\com.netforgedev.geoforgestudio` ذخیره می‌شوند.
- **نسخه پرتابل (`*-windows-x64-portable.zip`):** فایل زیپ را در هر پوشه‌ای (یا روی فلش USB) استخراج و `GeoForge Studio.exe` را اجرا کنید. به دلیل وجود فایل `portable.flag` کنار برنامه، تمام تنظیمات و دیتابیس‌ها در پوشه `data/` کنار خود فایل اجرایی ذخیره می‌شوند.
- *نکته SmartScreen:* از آنجا که بیلدهای رایگان گواهی پولی Code Signing ندارند، در اولین اجرا ممکن است پنجره آبی Windows SmartScreen نمایش داده شود؛ روی **More info → Run anyway** کلیک کنید.

### 🍎 مک (macOS — Apple Silicon و Intel)
- فایل `.dmg` متناسب با پردازنده خود را دانلود کنید (`aarch64` برای مک‌های M1 تا M4 و `x86_64` برای Intel)، باز کنید و **GeoForge Studio** را به پوشه **Applications** بکشید.
- *نکته Gatekeeper:* در اولین اجرا اگر مک پیغام عدم تایید توسعه‌دهنده نشان داد، یک‌بار دستور زیر را در Terminal اجرا کنید:

</div>

```bash
xattr -cr "/Applications/GeoForge Studio.app"
```

<div dir="rtl">

### 🐧 لینوکس (Linux)
- **فایل `.AppImage` (پیشنهادی — قابل اجرا روی تقریباً همه توزیع‌ها):**

</div>

```bash
chmod +x GeoForge-Studio_*.AppImage
./GeoForge-Studio_*.AppImage
```

<div dir="rtl">

- **اوبونتو / دبیان (`.deb`):** `sudo apt install ./geo-studio_*.deb`
- **فدورا / RHEL (`.rpm`):** `sudo dnf install ./geo-studio-*.rpm`

### 🤖 اندروید (Android arm64)
1. فایل `GeoForge-Studio-*-android-arm64.apk` را از بخش Releases دانلود کنید.
2. در تنظیمات گوشی گزینه **Install unknown apps** را برای مرورگر یا فایل‌منیجر فعال کنید.
3. فایل `.apk` را نصب و اجرا کنید. تمام دیتابیس‌ها بدون نیاز به دسترسی حافظه خارجی در فضای امن داخلی اپلیکیشن ذخیره می‌شوند.

---

## 🧭 آموزش سریع کار با برنامه

1. **دانلود اولین دیتابیس آفلاین:**
   - وارد تب **Databases (دیتابیس‌ها)** شوید؛ در بخش **Database Hub** روی **Modular Columns** کنار **GeoForge Global (V3)** یا **GeoForge Iran** کلیک کنید تا ماژول‌های دلخواه را انتخاب کنید (مثلاً برداشتن تیک `City` یا `Reverse CSR` فضای دیسک را کاهش می‌دهد) و سپس **Download / Update** را بزنید.
   - همچنین می‌توانید هر پوشه GeoForge V3 یا فایل محلی `.mmdb` / `.bin` / `.csv` را از طریق دکمه‌های بالای صفحه اضافه کنید.
2. **مقایسه هم‌زمان دیتابیس آفلاین و API آنلاین:**
   - در تب **Lookup (جستجو)** دو یا چند منبع (مثلاً **GeoForge Global V3** و **ipwho.is**) را انتخاب کنید و یک IP، IPv6 یا دامنه (مثل `github.com`) وارد کنید تا خروجی و سرعت پاسخ (`µs` در برابر `ms`) را کنار هم ببینید.
3. **ساخت قوانین فایروال (جستجوی معکوس):**
   - وارد تب **Reverse & Rules** شوید، دیتابیس GeoForge V3 یا CSV را انتخاب کنید، فیلد **Country** (`IR`) یا **ASN** (`AS15169`) را وارد کرده، تیک **Summarize as CIDR** را بزنید و خروجی آماده برای **MikroTik**، **Nginx**، **iptables**، **nftables** یا **Sing-box** دریافت کنید.
4. **اتصال به هر API دلخواه:**
   - در تب **APIs** یکی از پروفایل‌های آماده را ویرایش یا روی **+ GeoForge Worker** بزنید یا روی **New Custom API** کلیک کنید؛ الگوی URL (`{ip}`, `{token}`)، روش احراز هویت، آدرس Batch و نگاشت JSONPath را تنظیم و با دکمه **Live Test** آن را آزمایش کنید.

---

## 💻 توسعه محلی و بیلد

</div>

```bash
# اجرای تست‌های هسته Rust
cargo test --workspace --exclude geo-studio

# نصب پکیج‌های فرانت‌اند و تولید آیکون‌های همه پلتفرم‌ها
pnpm --dir apps/studio install
pnpm --dir apps/studio tauri icon app-icon.svg

# بررسی خطاها و هشدارهای Svelte/TypeScript
pnpm --dir apps/studio check

# اجرای محیط توسعه دسکتاپ
pnpm --dir apps/studio tauri dev

# ساخت نسخه نصبی دسکتاپ
pnpm --dir apps/studio tauri build
```

<div dir="rtl">

---

## 🚀 انتشار نسخه جدید از طریق ترمینال (Annotated Git Tags)

این پروژه از استانداردهای **Semantic Versioning 2.0.0** و **Keep a Changelog** پیروی می‌کند. کافیست تگ را با متن دلخواه از ترمینال بسازید و پوش کنید تا GitHub Actions ریلیز استاندارد، نصاب‌ها، نسخه پرتابل ویندوز، APK اندروید و فایل `SHA256SUMS.txt` را منتشر کند:

</div>

```bash
git tag -a v1.0.0 -m "### Added
- انتشار اولین نسخه پایدار GeoForge Studio
- موتور Zero-Copy برای GeoForge V3، MMDB، IP2Location و CSV
- ۵ تم مدرن (شامل True OLED) و فونت‌های متن‌باز فارسی/انگلیسی (Inter و Vazirmatn)"

git push origin v1.0.0
```

<div dir="rtl">

---

## 📜 لایسنس و منابع
- **نرم‌افزار:** © 2026 **NetForgeDev**. منتشر شده تحت **GeoForge Studio Source-Available License** — رایگان برای استفاده شخصی و داخلی؛ هرگونه بازتوزیع، تغییر نام (Rebranding)، فروش تجاری یا انتشار در استورها بدون مجوز کتبی ممنوع است ([LICENSE](LICENSE)).
- **فونت‌ها و پرچم‌ها:** فونت‌های متن‌باز (`Inter` و `Vazirmatn` تحت لایسنس SIL OFL-1.1) و پرچم‌های گرافیکی (`flag-icons` تحت لایسنس MIT).
- **دیتابیس‌ها:** فایل‌های هفتگی V3 از [NetForgeDev/GeoForge](https://github.com/NetForgeDev/GeoForge). دیتابیس‌های شخص ثالث تابع لایسنس ارائه‌دهنده مربوطه هستند.

</div>