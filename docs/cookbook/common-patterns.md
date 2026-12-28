# Cookbook: частые паттерны

Рецепты для решения типичных задач в визуальных новеллах.

## Ветвление истории

### Простое ветвление

```
label start:
    menu:
        "Помочь незнакомцу":
            jump help_stranger
        "Пройти мимо":
            jump ignore_stranger

label help_stranger:
    narrator "Ты помогаешь незнакомцу."
    $ kindness = kindness + 1
    jump continue_story

label ignore_stranger:
    narrator "Ты проходишь мимо."
    jump continue_story

label continue_story:
    narrator "История продолжается..."
```

### Ветвление с переменными

```
label start:
    $ trust = 0
    
    mei "Можно я тебе доверяю?"
    
    menu:
        "Конечно!":
            $ trust = trust + 10
            mei "Спасибо!"
        "Не уверен...":
            $ trust = trust - 5
            mei "Понимаю..."
    
    if trust > 5:
        mei "Ты хороший человек."
    else:
        mei "Будем знакомы."
```

## Статистика персонажей

### Отслеживание отношений

```
label start:
    $ mei_affection = 0
    $ rin_affection = 0
    
    # Сцена с Mei
    show mei happy
    mei "Привет!"
    
    menu:
        "Улыбнуться в ответ":
            $ mei_affection = mei_affection + 2
        "Пожать руку":
            $ mei_affection = mei_affection + 1
        "Promолчать":
            $ mei_affection = mei_affection - 1
    
    # Сцена с Rin
    show rin neutral
    rin "Давно не виделись."
    
    menu:
        "Обнять":
            $ rin_affection = rin_affection + 3
        "Поздороваться":
            $ rin_affection = rin_affection + 1
    
    # Проверка результатов
    if mei_affection > rin_affection:
        jump mei_route
    else:
        jump rin_route
```

### Достижения

```
label start:
    $ puzzles_solved = 0
    
    # Глава 1
    menu:
        "Решить головоломку":
            $ puzzles_solved = puzzles_solved + 1
            narrator "Головоломка решена!"
        "Пропустить":
            narrator "Ты идёшь дальше."
    
    # В конце главы
    if puzzles_solved >= 3:
        $ unlock("puzzle_master")
        narrator "Достижение: Мастер головоломок!"
```

## Множественные концовки

### Простые концовки

```
label start:
    $ points = 0
    
    #积累 очков в течение игры
    menu:
        "Хороший выбор":
            $ points = points + 10
        "Плохой выбор":
            $ points = points - 10
    
    # Проверка в конце
    label ending_check:
        if points > 20:
            jump good_ending
        elif points > 0:
            jump normal_ending
        else:
            jump bad_ending

label good_ending:
    narrator "Истинная концовка!"
    return

label normal_ending:
    narrator "Обычная концовка."
    return

label bad_ending:
    narrator "Плохая концовка."
    return
```

### Сложные концовки с флагами

```
label start:
    $ saved_friend = false
    $ found_secret = false
    
    # Сцена 1: спасение друга
    menu:
        "Спасти друга":
            $ saved_friend = true
            jump scene_with_friend
        "Спасать себя":
            jump scene_alone

label scene_with_friend:
    # ... сцена с другом
    jump midpoint

label scene_alone:
    # ... сцена одному
    jump midpoint

label midpoint:
    if saved_friend:
        $ friendship_bonus = true
    
    # Сцена 2: поиск секрета
    menu:
        "Исследовать подвал":
            $ found_secret = true
        "Не рисковать":
            pass
    
    jump final

label final:
    if saved_friend and found_secret:
        jump true_ending
    elif saved_friend:
        jump good_ending
    elif found_secret:
        jump secret_ending
    else:
        jump normal_ending
```

## Локализация

### Переключение языка

```
label start:
    menu "Выберите язык / Choose language":
        "Русский":
            $ language = "ru"
        "English":
            $ language = "en"
    
    if language == "ru":
        jump russian_story
    else:
        jump english_story

label russian_story:
    narrator "Ты просыпаешься утром."
    mei "Доброе утро!"
    jump menu

label english_story:
    narrator "You wake up in the morning."
    mei "Good morning!"
    jump menu
```

## Галерея CG

### Разблокировка изображений

```
label start:
    # При просмотре CG
    scene cg_sunset
    $ unlock("cg_sunset")
    
    # В галерее
    label gallery:
        if is_unlocked("cg_sunset"):
            scene cg_sunset
        else:
            narrator "CG ещё не разблокировано."
```

## Сохранение и загрузка

### Продолжение после перезапуска

```fbl
label start:
    if has_save("chapter_1"):
        load "chapter_1"
    save "chapter_1"
    narrator "Глава 1 начинается..."
```

После загрузки выполнение продолжается со строки после `save`. Для ручного
выбора слота в игре можно открыть оверлей.

```fbl
label start:
    menu:
        "Новая игра":
            save "manual_save"
            narrator "Утро."
        "Загрузить игру":
            overlay
```

## Анимации и эффекты

### Тряска экрана

```
label explosion:
    # Имитация тряски через смену сцен
    scene room
    pause 0.1
    scene room at night
    pause 0.1
    scene room
    pause 0.1
    narrator "Взрыв!"
```

### Мерцание

```
label lightning:
    scene dark_room
    pause 0.5
    scene bright_room
    pause 0.2
    scene dark_room
    pause 0.3
    scene bright_room
    pause 0.2
    scene dark_room
```

## Флэшбеки

```
label present_day:
    narrator "Сегодняшний день..."
    
    # Флэшбек
    $ flashback = true
    jump flashback_scene
    
    # Возврат в настоящее
    label after_flashback:
        $ flashback = false
        narrator "...и мы снова в настоящем."

label flashback_scene:
    narrator "Раньше, много лет назад..."
    # ... сцена флэшбека
    jump after_flashback
```

## Сны

```
label bedroom:
    narrator "Ты засыпаешь..."
    
    # Сновидение
    scene dream_world
    narrator "Странный сон..."
    
    menu:
        "Продолжить спать":
            jump wake_up
        "Проснуться":
            jump sudden_wake

label dream_world:
    # ... события во сне
    jump bedroom

label wake_up:
    narrator "Ты продолжаешь видеть сон."
    jump dream_world

label sudden_wake:
    narrator "Резкое пробуждение!"
    jump morning
```

## Миниигры

### Простая угадайка

```
label guessing_game:
    $ secret_number = 42
    $ attempts = 0
    
    label guess_loop:
        $ attempts = attempts + 1
        
        if attempts > 3:
            narrator "Слишком много попыток!"
            jump game_over
        
        menu "Введите число (1-100)":
            "50":
                narrator "Слишком много!"
                jump guess_loop
            "25":
                narrator "Мало!"
                jump guess_loop
            "42":
                narrator "Правильно!"
                jump victory
    
    label victory:
        narrator "Ты угадал!"
        return
    
    label game_over:
        narrator "Игра окончена."
        return
```

## Динамические имена

### Переменные в именах

```
label start:
    $ character_name = "Мир"
    $ greeting = "Привет, {character_name}!"
    
    narrator greeting
```

## Циклы

### Простой цикл

```
label start:
    $ day = 1
    
    label day_loop:
        narrator "День {day}"
        $ day = day + 1
        
        if day <= 5:
            jump day_loop
    
    narrator "Прошло 5 дней."
```

### Цикл с выходом

```
label start:
    $ health = 100
    
    label battle_loop:
        narrator "Бой продолжается... (HP: {health})"
        
        $ health = health - 20
        
        if health > 0:
            jump battle_loop
        
        narrator "Победа!"
```

## Продвинутые техники

### Скрытые выборы

```
label start:
    # Игрок не видит все опции сразу
    menu:
        "Поговорить с Mei":
            jump talk_mei
        "Поговорить с Rin":
            jump talk_rin
        "Уйти":
            jump leave
    
    # Скрытая опция появляется при определённых условиях
    if has_key == true:
        menu:
            "Открыть дверь":
                jump secret_room
```

### Таймеры

```
label timed_choice:
    narrator "У тебя есть 10 секунд!"
    
    # Имитация таймера через последовательность
    pause 3.0
    menu:
        "Быстрое действие":
            jump quick_action
        "Медленное действие":
            jump slow_action

label quick_action:
    narrator "Ты успел!"
    return

label slow_action:
    narrator "Слишком поздно!"
    return
```

Эти паттерны покрывают большинство типовых задач в визуальных новеллах. Комбинируйте их для создания сложных историй!