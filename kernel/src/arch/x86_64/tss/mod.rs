#[repr(C, packed)]
pub struct Tss {
    _res1: u32,
    pub rsp0: u64,
    pub rsp1: u64,
    pub rsp2: u64,
    _res2: u64,
    pub ist: [u64; 7],
    _r3: u16,
    _r4: u16,
    pub iopb_offset: u16,
}

impl Tss {
    pub const fn new() -> Self {
        Tss {
            _res1: 0,
            rsp0: 0,
            rsp1: 0,
            rsp2: 0,
            _res2: 0,
            ist: [0; 7],
            _r3: 0,
            _r4: 0,
            iopb_offset: 0,
        }
    }
}

pub static mut TSS: Tss = Tss::new();
