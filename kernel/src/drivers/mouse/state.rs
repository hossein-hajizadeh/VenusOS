use crate::services::console;

const WIDTH: usize = 80;
const HEIGHT: usize = 25;
const SPEED_DIV: i16 = 6;

struct MouseState {
    row: usize,
    col: usize,
    visible: bool,
    acc_x: i16,
    acc_y: i16,
}

impl MouseState {
    const fn new() -> Self {
        Self {
            row: HEIGHT / 2,
            col: WIDTH / 2,
            visible: false,
            acc_x: 0,
            acc_y: 0,
        }
    }
}

static mut STATE: MouseState = MouseState::new();

pub fn update(dx: i8, dy: i8) {
    unsafe {
        let state = &mut STATE;

        if !state.visible {
            console::invert_cell(state.row, state.col);
            state.visible = true;
        }

        if dx == 0 && dy == 0 {
            return;
        }

        state.acc_x = state.acc_x.saturating_add(dx as i16);
        state.acc_y = state.acc_y.saturating_add(dy as i16);

        let step_x = state.acc_x / SPEED_DIV;
        let step_y = state.acc_y / SPEED_DIV;
        state.acc_x -= step_x * SPEED_DIV;
        state.acc_y -= step_y * SPEED_DIV;

        if step_x == 0 && step_y == 0 {
            return;
        }

        let mut new_row = state.row as i16 + step_y;
        let mut new_col = state.col as i16 + step_x;

        if new_row < 0 {
            new_row = 0;
        } else if new_row >= HEIGHT as i16 {
            new_row = HEIGHT as i16 - 1;
        }

        if new_col < 0 {
            new_col = 0;
        } else if new_col >= WIDTH as i16 {
            new_col = WIDTH as i16 - 1;
        }

        let new_row = new_row as usize;
        let new_col = new_col as usize;

        if new_row == state.row && new_col == state.col {
            return;
        }

        console::restore_cell(state.row, state.col);
        state.row = new_row;
        state.col = new_col;
        console::invert_cell(state.row, state.col);
    }
}
