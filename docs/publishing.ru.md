# Как выпускать и выкладывать

## Новая версия

1. Поменяй `version` в `Cargo.toml` и собери программу один раз, чтобы обновился `Cargo.lock`.
2. В `CHANGELOG.md` переименуй «Unreleased» в `## 0.5.0 - 2027-01-10` и добавь сверху новый пустой «Unreleased».
3. Закоммить, запушь и поставь тег с тем же номером:

       git tag v0.5.0
       git push origin v0.5.0

Дальше всё делает GitHub: тесты, сборка, выпуск с текстом из `CHANGELOG.md`, манифест для Scoop и пакет для Store. Установленные программы обновятся сами в течение четырёх часов. Файл выпуска должен называться `BudsBar.exe`, а тег совпадать с версией, иначе обновление его не найдёт.

Если выпуск оказался плохим, удали его на GitHub: программа ставит только последний. Назад она не откатывается, поэтому исправление выпускай с номером больше.

## VirusTotal

Каждый выпуск сам отправляется на VirusTotal, и результат попадает в значок во всех README и в текст выпуска. Для этого нужен ключ, один раз:

1. Зарегистрируйся на <https://www.virustotal.com/gui/join-us> и возьми ключ на <https://www.virustotal.com/gui/my-apikey>. Он бесплатный.
2. На GitHub открой Settings, Secrets and variables, Actions, New repository secret. Имя `VT_API_KEY`, значение ключ.

Без ключа выпуск проходит как обычно, а значок показывает прошлую версию. Проверить уже готовый выпуск: Actions, VirusTotal, Run workflow.

Если какой-то антивирус ругается, проверка падает, значок не меняется, а в её итоге написано, кто и на что. На маленькие новые exe без подписи так бывает по ошибке: напиши этому антивирусу о ложном срабатывании и запусти проверку ещё раз. Галочка `anyway` ставит на значок то, что есть.

## Microsoft Store

Один раз:

1. Начни регистрацию с <https://storedeveloper.microsoft.com>: с этой страницы она бесплатная для физлиц. Тип аккаунта Individual. Понадобятся личный аккаунт Microsoft, удостоверение личности и селфи. Если тебе нет 18, нужно согласие родителей.
2. Заведи отдельную почту для поддержки: Microsoft может показать её всем.
3. В Partner Center создай приложение MSIX и займи имя BudsBar.
4. На странице Product identity возьми три значения и запиши их на GitHub: Settings, Secrets and variables, Actions, Variables.
   - `STORE_NAME`: Package/Identity/Name
   - `STORE_PUBLISHER`: Package/Identity/Publisher, начинается с `CN=`
   - `STORE_PUBLISHER_NAME`: Package/Properties/PublisherDisplayName

Для каждой версии:

1. Открой на GitHub Actions, последний Release и скачай внизу страницы `BudsBar.msix`. Если переменные появились после выпуска, сначала перезапусти его шаг.
2. Загрузи файл в новую отправку (submission). Тексты, картинки и ответ про runFullTrust лежат в [store/listing.md](../store/listing.md).
3. Отправь на проверку. Подпишет пакет сама Microsoft.

Store не принимает версии, которые начинаются с нуля, поэтому 0.4.0 там называется 1.4.0.0.

## winget

После выпуска:

    ./store/winget.ps1 -Version 0.4.0
    winget validate --manifest dist\winget\manifests\m\megatocha\BudsBar\0.4.0

Папку `manifests` из `dist\winget` отправь пул-реквестом в [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), одна версия на пул-реквест. Его проверяют роботы и человек.

## Scoop

Ничего делать не надо: `bucket/budsbar.json` обновляется вместе с выпуском, и Scoop берёт программу прямо из этого репозитория.
