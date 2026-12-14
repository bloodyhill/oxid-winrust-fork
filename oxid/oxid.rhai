// name: Oxid shortcuts
// author: Oxid
// description: Window habits for the Oxid dock: cycle an app's windows, hide the others, quit an app with all its windows
// permissions: windows

// Win+Alt+N : the next window of the app in front
hotkey "Win+Alt+N" {
    let a = active();
    let mine = [];
    for w in windows() {
        if w.app == a.app { mine.push(w); }
    }
    if mine.len() > 1 {
        let next = 0;
        for i in 0..mine.len() {
            if mine[i].title == a.title { next = (i + 1) % mine.len(); }
        }
        mine[next].focus();
    }
}

// Win+Alt+H : hide the others, keep only the app in front
hotkey "Win+Alt+H" {
    let a = active();
    for w in windows() {
        if w.app != a.app { w.minimize(); }
    }
}

// Ctrl+Alt+Q : quit the app in front, every window of it
hotkey "Ctrl+Alt+Q" {
    let a = active();
    for w in windows() {
        if w.app == a.app { w.close(); }
    }
}

command "Hide others" {
    let a = active();
    for w in windows() {
        if w.app != a.app { w.minimize(); }
    }
}
