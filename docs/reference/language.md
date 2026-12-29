# Справочник по языку Fabellum Script

Полная документация по всем конструкциям языка Fabellum Script v0.1.

## Метки (Labels)

Метки определяют точки входа в программу и позволяют переходить между частями истории.

```
label start:
    narrator "Начало истории"
    jump menu

label menu:
    menu:
        "Продолжить":
            jump game
        "Выйти":
            return
```

### Параметры меток

Метки могут принимать параметры:

```
label greeting(name, time):
    "{name}, доброе {time}!"

label start:
    $ greeting("Мир", "вечер")
```

## Сцены (Scenes)

Сцены меняют фоновое изображение.

```
scene room                    # базовая сцена
scene room at night           # сцена с вариантом
scene room with fade          # сцена с переходом
scene room at night with fade # комбинированно
```

### Определение сцен

```
image bg = "assets/images/background.png"

label start:
    scene bg  # использует определённое изображение
```

## Персонажи и спрайты

### Показать персонажа

```
show mei                    # показать персонажа
show mei happy              # с выражением
show mei at left            # с размещением
show mei with fade          # с переходом
show mei happy at left with fade    # комбинированно
show mei zorder 10          # с z-порядком (слоем)
```

### Скрыть персонажа

```
hide mei                    # скрыть персонажа
hide mei with fade          # с переходом
```

### Размещения (Transforms)

Размещения определяют позицию и вид спрайта:

```
transform left:
    xalign 0.2              # 20% от левого края

transform center:
    xalign 0.5              # по центру
    yalign 1.0              # внизу

transform big:
    zoom 1.5                # увеличить в 1.5 раза

transform transparent:
    alpha 0.5               # полупрозрачность

transform rotated:
    rotate 45               # повернуть на 45 градусов
```

Использование:

```
show mei at left
show mei at center
show mei happy at big
```

### Z-порядок

Z-порядок определяет, какой спрайт будет поверх другого:

```
show mei zorder 1           # ниже
show rin zorder 2           # выше mei
show yuki zorder 3          # ещё выше
```

Без zorder персонажи отображаются в порядке-show (последний поверх).

## Диалог

### Реплики персонажей

```
mei "Привет!"
rin "Привет, mei."
```

### Повествование

```
narrator "Ты просыпаешься утром."
```

### Имена с пробелами

```
"Dr. Watson" "Элементарно, мой дорогой доктор."
```

## Выбор (Menu)

### Простой выбор

```
menu:
    "Вариант 1":
        narrator "Выбран вариант 1"
    "Вариант 2":
        narrator "Выбран вариант 2"
```

### Выбор с заголовком

```
menu "Что ты сделаешь?":
    "Исследовать комнату":
        jump explore
    "Позвонить другу":
        jump call
```

### Возврат к выбору

```
label ask_name:
    menu:
        "Как тебя зовут?":
            $ name = "Алиса"
        "Не скажу":
            $ name = "Аноним"
    return  # вернуться к месту вызова
```

## Переходы

### Jump

```
jump next_scene             # перейти к метке
```

### Вызов с возвратом

```
call cutscene
# после выполнения cutscene вернётся сюда

label cutscene:
    narrator "Кат-сцена"
    return                  # вернуться к вызывающему коду
```

### Условный переход

```
if trust > 10:
    jump good_ending
else:
    jump bad_ending
```

## Переменные

### Объявление

```
$ trust = 0
$ name = "Мир"
$ choices = []
```

### Присваивание

```
$ trust = 10
$ trust += 5
$ trust -= 3
$ trust *= 2
$ trust /= 2
```

### Условные выражения

```
$ is_happy = trust > 5
$ greeting = "Привет" if trust > 0 else "Привет, незнакомец"
```

## Музыка и звук

### Музыка и фоновый звук

```
music "assets/audio/theme.ogg"     # воспроизвести музыку
ambient "assets/audio/rain.ogg"    # включить шум дождя
music stop fadeout 2                # плавно убрать музыку за две секунды
ambient stop                        # сразу выключить дождь
```

Музыка и фон играют по кругу независимо друг от друга. Переходы не
задерживают сюжет. Например, команда `music "assets/audio/next.ogg" fadeout 2 fadein 1`
сразу запускает новый трек. За секунду его громкость вырастет от тишины до обычной,
а предыдущий трек затихнет за две секунды.

Для `ambient` действуют те же правила. Длительность задаётся неотрицательным
числом секунд. Ноль означает мгновенную смену. Параметры можно указывать
в любом порядке по одному разу. Для `stop` доступен только `fadeout`.
При восстановлении канала из сохранения `fadein` не повторяется.

### Звуковые эффекты

```
sound "assets/audio/click.ogg"     # воспроизвести звук
sound stop fadeout 0.5             # убрать эффекты за полсекунды
```

Команда `sound stop` сразу останавливает все текущие эффекты. С `fadeout`
они затихают, пока сюжет продолжается. Голос, музыка, атмосфера и новые
эффекты продолжают звучать независимо.

### Голос

```
voice "assets/audio/dialogue.ogg"  # воспроизвести голос
```

## Переходы (Transitions)

Переходы анимируют смену сцен и спрайтов:

```
scene room with fade
scene room with dissolve
scene room with wipeleft
scene room with Wipe(0.5, direction="left")
```

### Доступные переходы

- `fade` — затухание
- `dissolve` — растворение
- `wipeleft`, `wiperight`, `wipeup`, `wipedown` — стирание
- `Wipe(time, direction)` — настраиваемое стирание
- `Dissolve(time)` — настраиваемое растворение
- `Fade(time, ...)` — настраиваемое затухание

## Определение изображений

```
image bg = "assets/images/background.png"
image mei = "assets/sprites/mei"
image cg_1 = "assets/images/cg_1.png"
```

Использование:

```
scene bg
show mei
```

## Стилизация текста

```
style dialogue:
    size 24
    color "#ffffff"
    speaker "#ffff00"
    background "#000000"
    alpha 0.8
    yalign 1.0
```

Применение стиля автоматически для всех последующих реплик.

## Паузы

```
pause                    # ждать клика
pause 2.0                # ждать 2 секунды или клик
```

## Preload

Предварительная загрузка ассетов:

```
preload scene room
preload scene room at night
preload character mei
preload character mei happy
```

## Expressions

Выражения могут использоваться в условиях и присваиваниях:

```
$ x = 5 + 3              # арифметика
$ name = "Мир" + "!"     # конкатенация строк
$ is_true = 5 > 3        # сравнение
$ result = a if b else c # тернарный оператор
```

## Комментирование

```
# Это комментарий
narrator "Текст"  # это тоже комментарий
```

## Полный пример

```
# Определяем изображения
image bg = "assets/images/room.png"
image mei = "assets/sprites/mei"

# Определяем размещения
transform left:
    xalign 0.2

transform center:
    xalign 0.5

# Начало истории
label start:
    music "assets/audio/theme.ogg"
    scene bg
    
    narrator "Ты просыпаешься в незнакомой комнате."
    
    show mei happy at left
    mei "Наконец-то ты проснулся!"
    
    menu "Что ты скажешь?":
        "Где я?":
            mei "Ты в моей комнате. Я нашла тебя без сознания."
            $ trust = trust + 1
        "Кто ты?":
            mei "Я Mei. Мы ведь не знакомы?"
            $ trust = trust + 2
    
    if trust > 1:
        mei "Ты кажется честным."
    
    narrator "Конец первой главы."
    
    jump end

label end:
    narrator "Продолжение следует..."
    return
```

Этот справочник покрывает основные возможности языка. Для продвинутых возможностей смотрите [спецификацию](../../spec/fbl-0.1.md).