## 1.5.1

- Fixes streaks: a new task that was first done before the day it was due no longer goes back to 1 the next time, with a day marked as missed that was not.
- A task with a target, such as `gym, 5 times a week`, shows `3/5 this week, no full week yet` until its first full week, instead of 0 weeks in a row.
- `streaks` is the same as `streak`.

## 1.5.0

- Mark a task as done on an earlier day, if you forgot to tick it: `did gym yesterday`, `did gym fri` or `did gym 3 days ago`. `did gym` asks which of the last seven days, and `did` or `did fri` lists the tasks to tick for that day.
- On a picked task, `y` or the did button shows the last seven days. ctrl+z undoes it.
- A repeating task shows how often it repeats first, where one with a target shows its progress: `every day, due today`. Short lists show it too.

## 1.4.0

- A repeating task can have a target: `task gym, 5 times a week`, or `twice a month`. Tick it on any days. It shows how far you are, such as `3/5 this week`, and starts again each week or month. A day counts once.
- `streak gym` counts the weeks or months in a row that reached the target.
- `tomorrow` also lists a repeating task that was ticked today and is due again tomorrow, as on the phone.
- The licences of the libraries in the program are installed with it.

## 1.3.0

- Steel sections: `310ub40.4 6m x4` gives the weight. Also UC, PFC, SHS, RHS, CHS, angle and flat, such as `100x50x3 rhs 6m`.
- `tap m12` gives the tapping drill, and `bolt m12` the spanner and clearance hole. Inch threads too: `tap 1/2 unc`, `tap 10-32`, `bolt 1/2`.
- `streak gym` shows how many times in a row you did a repeating task, and its last five weeks. `streak` alone lists them all.
- `week` is a weekly review: what you finished, what is overdue, and what is due in the next seven days.

## 1.2.1

- Picture brightness goes down to 0%, and darker and lighter move it by 1% up to 20%. It starts at 10%.

## 1.2.0

- The background picture can be darker or brighter: `brightness 60`, or darker and lighter in the options.

## 1.1.0

- Tasks can be due, and can repeat: `task bins out every mon 7am`, or on chosen days: `every mon wed fri`. Repeating tasks can be ticked here too.
- `done`, `done week` and more list what you ticked, here or on the phone.
- A notification when a task with a time is due, with buttons for done and in 1 hour. `remind` adds a task that syncs with the phone. Also `timer`, `today` and `tomorrow`.
- Pin, move, and tag notes and tasks. Notes can have several lines.
- A panel with your tasks at the edge of the screen.
- Open programs, folders and sites by name, search the web, and give programs your own names.
- Routines that run several commands, and shortcuts of your own for any command.
- Save the text selected in another program as a note.
- Events for your calendar program.
- Export as text, a Word document or a table.
- A picture as the background, in green or colour.

## 1.0.1
Fixes the window flashing and leaving parts out on Arch and other systems with WebKitGTK 2.54.

## 1.0.0
The first version. Notes and tasks in one window with a prompt, a quick prompt over any program, and a tray icon. Add, edit, tick, delete, undo and search, all from the keyboard. Sums, units and plate weights. Boxes can be moved, and text size and transparency changed. Notes are shared with CLI Launcher through one file.
