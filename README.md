<div align="center">

# ✦ Star Side Fence

**Стеклянная боковая панель для Windows 11, написанная на Rust**

[![Release](https://img.shields.io/github/v/release/z1oy-ai/star-side-fence?style=for-the-badge&color=6864e0&label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F)](https://github.com/z1oy-ai/star-side-fence/releases/latest)
![Windows 11](https://img.shields.io/badge/Windows-11-0078d4?style=for-the-badge)
![Rust](https://img.shields.io/badge/Rust-b7410e?style=for-the-badge&logo=rust&logoColor=white)

### [⬇ Скачать](https://github.com/z1oy-ai/star-side-fence/releases/latest)

<img src="docs/banner.png" alt="Панель свёрнутая, в процессе открытия, в светлой и тёмной теме" width="900">

</div>

---

Пока панель не нужна, это одна маленькая звезда поверх окон. Нажми на неё: звезда прокрутится, а снизу плавно выедет меню.

<div align="center">
<img src="docs/animation.gif" alt="Анимации открытия панели" width="300">
</div>

## Кнопки

| Кнопка | Клик | Правый клик |
|:--|:--|:--|
| ✦ Звезда | открыть или свернуть панель | закрыть программу |
| 📅 Календарь | Google Календарь в браузере | закрыть программу |
| 💬 Discord | приложение Discord, а если его нет — сайт | закрыть программу |
| 📁 Проводник | открыть проводник | запуск от имени администратора |
| 📊 Диспетчер задач | открыть диспетчер задач | запуск от имени администратора, **настройки** |

Панель можно перетащить мышью в любое место — она запомнит его.

## Настройки

Правый клик по диспетчеру задач → **Настройки**. Окно с кнопками как на Mac: красная закрывает, зелёная сворачивает, жёлтая разворачивает.

<div align="center">
<img src="docs/settings-dark.png" alt="Настройки в тёмной теме" width="420">
<img src="docs/settings-light.png" alt="Настройки в светлой теме" width="420">
</div>

| Настройка | Значения |
|:--|:--|
| Тема | тёмная, светлая, как в системе |
| Анимация | плавная, пружина, каскад, без анимации |
| Скорость анимации | 0.5x – 5x, по умолчанию 1x |
| Размер панели | 70 – 160% |
| Расстояние между кнопками | 62 – 100 |
| Непрозрачность | 40 – 100% |
| Увеличение значка под курсором | 0 – 30% |
| Вращение звезды | вкл / выкл |

> Windows 11 может открыть проводник с обычными правами, даже если подтвердить запрос администратора.

## Установка

1. Открой [**Releases**](https://github.com/z1oy-ai/star-side-fence/releases/latest) и скачай `StarSideFence.exe`.
2. Запусти — установщик не нужен.
3. Если появится предупреждение SmartScreen: «Подробнее» → «Выполнить в любом случае».

## Сборка из исходников

Нужен [Rust](https://rustup.rs).

```sh
git clone https://github.com/z1oy-ai/star-side-fence
cd star-side-fence
cargo build --release
```

Готовый файл: `target/release/star-side-fence.exe`.

## Как устроено

| Файл | Что внутри |
|:--|:--|
| `src/win.rs` | окно панели, мышь, меню, запуск программ |
| `src/draw.rs` | отрисовка панели и анимации |
| `src/settings.rs`, `src/ui.rs` | окно настроек |
| `src/config.rs` | сохранение настроек |

Рисует [`tiny-skia`](https://github.com/linebender/tiny-skia), с Windows общается [`windows-sys`](https://github.com/microsoft/windows-rs). Без Electron и веб-технологий.

**Новая версия:** подними `version` в `Cargo.toml` и запушь в `main` — GitHub Actions соберёт программу и опубликует релиз.

---

<div align="center">
<sub>Дизайн вдохновлён концептом «Side Navigation» дизайнера Pierre Sù.</sub>
</div>
