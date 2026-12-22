# Ritro Launcher (نسخه Rust)

لانچر دسکتاپ RitroHub برای ویندوز با رابط گرافیکی بومی (eframe/egui) و یک فایل اجرایی مستقل. باز کردن مادها، فارسی سازها، بازی ها و ابزارهای سایت از داخل یک برنامه، با دانلودر داخلی، کتابخانه، حساب کاربری و تنظیمات.

## دریافت exe و فایل نصب (Setup)

سه راه وجود دارد. اگر Rust روی سیستم نداری، راه اول را برو.

### راه اول: ساخت خودکار با GitHub Actions (بدون نصب Rust)

1. پوشه `ritro-launcher` را در یک مخزن GitHub بگذار (یا این پوشه را به عنوان ریشه مخزن بساز).
2. در صفحه مخزن به تب Actions برو، گردش کار `build-windows` را انتخاب کن و Run workflow را بزن.
3. بعد از چند دقیقه، از بخش Artifacts فایل `RitroLauncher-windows` را دانلود کن. داخلش دو فایل است:
   - `ritro-launcher.exe` (فایل اجرایی تک فایلی)
   - `RitroLauncher-Setup.exe` (نصب کننده ویندوز)

اگر لانچر را داخل مخزن بزرگ تر سایت می گذاری (مثلا زیر `ritro/build68/ritro-launcher`)، فایل `.github/workflows/build-windows.yml` را به پوشه `.github/workflows` ریشه مخزن کپی کن و در آن این دو خط را اضافه کن:

```yaml
defaults:
  run:
    working-directory: ritro/build68/ritro-launcher
```

و در مرحله آخر (upload) مسیرها را با پیشوند `ritro/build68/ritro-launcher/` بنویس:

```yaml
path: |
  ritro/build68/ritro-launcher/target/release/ritro-launcher.exe
  ritro/build68/ritro-launcher/dist/RitroLauncher-Setup.exe
```

### راه دوم: ساخت روی ویندوز با Rust و Inno Setup

پیش نیازها: Rust (نصب با rustup از rustup.rs) و Inno Setup 6 (از jrsoftware.org/isdl.php). بعد داخل پوشه لانچر:

```bat
build-windows.bat
```

این اسکریپت دو کار می کند:
1. `cargo build --release` را اجرا می کند و فایل `target\release\ritro-launcher.exe` را می سازد.
2. با `ISCC` فایل `installer\installer.iss` را می سازد و `dist\RitroLauncher-Setup.exe` را می دهد.

اگر Inno Setup نصب نباشد، فقط exe ساخته می شود و اسکریپت آدرس آن را چاپ می کند.

### راه سوم: فقط exe بدون نصب کننده

```bat
cargo build --release
```

خروجی: `target\release\ritro-launcher.exe` (تک فایل، بدون نیاز به نصب چیز دیگری).

### نصب کننده چه کار می کند

- نصب در `Program Files\Ritro Launcher`
- ساخت میانبر در منوی Start و روی Desktop
- ثبت در لیست برنامه های ویندوز با Uninstaller
- آیکون برنامه از لوگوی گربه RitroHub (`assets/icon.ico`) گرفته می شود و داخل خود exe هم با build.rs حک می شود

اسکریپت جایگزین NSIS هم در `installer\ritro-launcher.nsi` هست (اگر ترجیح می دهی).

## امکانات

- فروشگاه: بازی های برتر، ردیف های صفحه اصلی سایت (محبوب در استیم، پرفروش ها، تازه ها، بازی ها، مادها، فارسی سازها، ابزارها و ...)، جستجو، دسته بندی (همه، بازی، ماد، فارسی ساز، ابزار) و مرتب سازی (جدیدترین، محبوب، امتیاز)
- صفحه هر آیتم: کاور و گالری، توضیحات، سیستم مورد نیاز، برچسب ها، امتیاز، نسخه ها و DLC ها، لینک های دانلود با انتخاب پارت، رمز فایل
- دانلودر داخلی: نوار پیشرفت، سرعت، درصد، توقف و ادامه (ادامه از همانجا با Range)، لغو، بررسی فضای دیسک، استخراج خودکار زیپ بعد از دانلود، باز کردن پوشه
- کتابخانه: در حال دانلود، نصب شده، محبوب ها (ذخیره محلی)
- حساب: ورود با نام کاربری و رمز سایت یا با توکن API، نمایش نام، سطح، وضعیت پرو، همگام سازی کتابخانه سایت با کتابخانه لانچر
- تنظیمات: آدرس سایت، رنگ لهجه (سفید، زیتونی برند، نارنجی، آبی، سبز یا کد رنگ دلخواه)، پوشه دانلود، استخراج خودکار
- ظاهر: مشکی کامل، سطوح #0b0b0b و #121212، عنوان سفید، متن #c9c9c9، گوشه های صفر، بدون حاشیه و سایه، آیکون های پیکسلی سایت، RTL

## دانلود در لانچر چطور کار می کند

- لینک خارجی (سایت منبع): لانچر مستقیم همان آدرس را با stream روی دیسک ذخیره می کند. نیازی به حساب نیست.
- فایل میزبانی شده روی سرور ریترو (`hosted`): اول `POST /api/downloads/{slug}/request` با کوکی یا توکن حساب صدا زده می شود، سرور یک لینک کوتاه مدت (پیش فرض 300 ثانیه) می دهد و لانچر فایل را stream می کند. اگر توکن وسط کار منقضی شود یا دانلود بعدا ادامه پیدا کند، لانچر دوباره درخواست می زند و از همان بایت ادامه می دهد.
- فایل ناقص با پسوند `.ritro-part` در پوشه `دانلود/<نام آیتم>/` می ماند؛ دانلود متوقف شده در فایل `queue.json` ذخیره می شود و بعد از باز کردن دوباره برنامه قابل ادامه است.
- پشتیبانی Range: اگر سرور به درخواست ادامه با کد 206 جواب بدهد از همانجا ادامه می یابد؛ اگر 200 بدهد از صفر شروع می شود؛ اگر 416 بدهد یا فایل را کامل فرض می کند یا پاک می کند و از نو می گیرد.
- سرعت: میانگین بایت در هر بازه حدود نیم ثانیه محاسبه و نمایش داده می شود.

## اچیومنت‌ها (نسخه ۱۰۵)

از صفحه «حساب» دکمه «فرستادن اچیومنت‌ها» را بزن. لانچر فایل‌های محلی اچیومنت را می‌خواند و فقط شناسه‌ها را با توکن حساب به سایت می‌فرستد؛ هیچ تصویری آپلود یا ذخیره نمی‌شود و آیکون‌ها از CDN خود استیم لود می‌شوند.

مسیرهایی که خوانده می‌شوند:

- Goldberg: `%APPDATA%\Goldberg SteamEmu Saves\<appid>\achievements.json` و `%LOCALAPPDATA%\Goldberg SteamEmu Saves\<appid>\achievements.json` (فرمت `{"ACH_NAME": {"earned": true, "earned_time": 1700000000}}`)
- Achievement Watcher Next و Achievement Watcher: همه فایل‌های `.json` داخل `%APPDATA%\Achievement Watcher Next`، `%APPDATA%\Achievement Watcher` و معادل‌های `%LOCALAPPDATA%` (appid از مسیر یا از فیلد خود فایل خوانده می‌شود)
- RUNE و CODEX: `%PUBLIC%\Documents\Steam\CODEX\<appid>\achievements.ini`، `%PUBLIC%\Documents\Steam\RUNE\<appid>\achievements.ini`، `%PROGRAMDATA%\Steam\CODEX\<appid>\achievements.ini` و `...\RUNE\...` (فرمت `[Achievements]` با خط‌های `ACH_NAME=1`)
- online-fix: `OnlineFix.ini` یا `steam_appid.txt` در پوشه بازی نصب‌شده و `steam_settings\achievements.json` یا `.ini`، به‌علاوه `%APPDATA%\OnlineFix` و `%LOCALAPPDATA%\OnlineFix`
- پوشه بازی‌هایی که لانچر در فهرست «نصب شده» می‌شناسد (پوشه والد فایل دانلودشده هم بررسی می‌شود)

ارسال به مسیر `POST /api/account/achievements/sync` انجام می‌شود و هر ردیف شامل `appid`، `api_name`، `unlocked`، `unlocked_at`، `game_title` و در صورت وجود `icon_hash` است. اچیومنت‌ها بعد از ارسال در تب «پروفایل» حساب (بخش «اچیومنت‌ها») و صفحه عمومی عضو نشان داده می‌شوند.

## چه چیزی از سمت سرور لازم است (برای نسخه بعد)

- هش فایل (`sha256`) در پاسخ جزئیات آیتم و پارت ها برای بررسی سالم بودن دانلود
- هدرهای `Accept-Ranges: bytes` و `Content-Length` روی لینک امضا شده سرور دانلود (برای ادامه مطمئن)
- یک مسیر تازه برای دریافت لینک دانلود به صورت JSON در هر بار ادامه (همین الان هم با request می شود، اما یک مسیر اختصاصی با `expires_at` صریح تمیزتر است)
- اگر قرار است بعضی دانلودها فقط برای حساب پرو باشد، همان بررسی در `request` انجام شود؛ لانچر وضعیت پرو را از `/api/account/me` می خواند و نمایش می دهد

## عیب یابی

- پنجره باز می شود ولی متن ها مربع هستند: فونت Estedad در `assets/fonts` باید هنگام build در دسترس باشد (فایل ها در مخزن هستند).
- دانلود فایل hosted خطای ورود می دهد: از بخش حساب وارد شو یا توکن API بگذار.
- استخراج rar یا 7z: یا از صفحه آیتم دکمه مرورگر را بزن، یا 7-Zip / WinRAR نصب کن. فایل های zip بدون هیچ ابزار جانبی داخل خود لانچر باز می شوند.
- اگر ویندوز SmartScreen هشدار داد چون exe امضای دیجیتال ندارد؛ Run anyway را بزن (امضای کد در نقشه راه است).
- ارتباط با سرور برقرار نمی شود: آدرس سایت در تنظیمات را چک کن (پیش فرض `https://ritrohub.ir`).

## ساختار فایل ها

```
ritro-launcher/
  Cargo.toml
  build.rs                 (حک آیکون در exe ویندوز)
  build-windows.bat        (build + Inno Setup)
  README-RS-FA.md
  THIRD-PARTY-NOTICES.md   (اطلاعیه مجوز AWNext و مجوزهای شخص ثالث)
  LICENSES/                (متن LGPL-3.0 و NOTICE مربوط به AWNext)
  LAUNCHER-DESIGN-FA.md    (سند طراحی کامل)
  installer/installer.iss  (Inno Setup)
  installer/ritro-launcher.nsi (NSIS جایگزین)
  .github/workflows/build-windows.yml
  assets/icon.ico, brand/cat.png, brand/logo.png, fonts/Estedad-Regular.ttf, icons/*.png
  src/main.rs              (رابط و صفحه ها)
  src/api.rs               (کلاینت API و مدل ها)
  src/download.rs          (مدیر دانلود، Range، استخراج)
  src/covers.rs            (بارگذاری کاورها)
  src/shaping.rs           (شکل دهی فارسی برای egui)
  src/store.rs             (تنظیمات و کتابخانه محلی)
```

## مجوز

کد لانچر MIT. فونت Estedad تحت SIL OFL. لوگو، تصویر گربه و آیکون های پیکسلی متعلق به RitroHub هستند.

این لانچر با Achievement Watcher Next (AWNext) کار می کند، ولی هیچ کد یا فایلی از AWNext داخل لانچر نیست: لانچر فقط کش اچیومنت AWNext را می خواند (`src/achievements.rs`) و پریست `Ritro.awpreset` را در پوشه presets آن کپی می کند (`src/main.rs`). AWNext تحت مجوز LGPL-3.0 است و مال Shirowwww و مشارکت کنندگان: https://github.com/Shirowwww/Achievement-Watcher-Next

متن کامل مجوز، اطلاعیه خود AWNext و توضیح این که چه چیزی استفاده شده در `THIRD-PARTY-NOTICES.md` و پوشه `LICENSES/` هست.
