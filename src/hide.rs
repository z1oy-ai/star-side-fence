//! Когда прятать панель.
/// Прямоугольник на экране: лево, верх, право, низ.
pub type Area = [i32; 4];

pub fn covers(window: Area, screen: Area) -> bool {
    window[0] <= screen[0] && window[1] <= screen[1] && window[2] >= screen[2] && window[3] >= screen[3]
}

pub fn overlaps(a: Area, b: Area) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// `window` — активное чужое окно и есть ли у него заголовок; `near` — курсор у места панели.
pub fn wanted(mode: usize, window: Option<(Area, bool)>, screen: Area, panel: Area, near: bool) -> bool {
    let Some((area, titled)) = window else { return false };
    // развёрнутое обычное окно с заголовком — это ещё не полный экран
    if mode >= 1 && !titled && covers(area, screen) {
        return true;
    }
    mode == 2 && !near && overlaps(area, panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = [0, 0, 1920, 1080];
    const PANEL: Area = [10, 300, 60, 700];

    #[test]
    fn rules() {
        let game = Some((SCREEN, false));
        let maximized = Some(([0, 0, 1920, 1040], true));
        let aside = Some(([500, 0, 900, 500], true));
        assert!(wanted(1, game, SCREEN, PANEL, true));
        assert!(!wanted(0, game, SCREEN, PANEL, false));
        assert!(!wanted(1, maximized, SCREEN, PANEL, false));
        assert!(wanted(2, maximized, SCREEN, PANEL, false));
        assert!(!wanted(2, maximized, SCREEN, PANEL, true));
        assert!(!wanted(2, aside, SCREEN, PANEL, false));
        assert!(!wanted(2, None, SCREEN, PANEL, false));
    }
}
