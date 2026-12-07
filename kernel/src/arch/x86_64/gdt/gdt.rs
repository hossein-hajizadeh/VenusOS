#![allow(static_mut_refs)]

use x86_64::{
    structures::gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector},
    structures::tss::TaskStateSegment,
    VirtAddr,
};

use x86_64::instructions::segmentation::Segment; // لازم برای set_reg()

pub static mut GDT: Option<(GlobalDescriptorTable, Selectors)> = None;
pub static mut TSS: Option<TaskStateSegment> = None;

pub struct Selectors {
    pub code: SegmentSelector,
    pub data: SegmentSelector,
    #[allow(dead_code)] // kept for debugging
    pub user_code: SegmentSelector,
    #[allow(dead_code)] // kept for debugging
    pub user_data: SegmentSelector,
    pub tss: SegmentSelector,
}

pub const DF_IST: usize = 0;

pub fn init() {
    unsafe {
        let mut tss = TaskStateSegment::new();

        // ساختن استک IST
        const STACK_SIZE: usize = 4096 * 5;
        static mut DF_STACK: [u8; STACK_SIZE] = [0; STACK_SIZE];

        let start = VirtAddr::from_ptr(DF_STACK.as_ptr());
        let end = start + STACK_SIZE;

        tss.interrupt_stack_table[DF_IST] = end;

        TSS = Some(tss);

        // ساخت GDT
        let mut gdt = GlobalDescriptorTable::new();

        let code = gdt.add_entry(Descriptor::kernel_code_segment());
        let data = gdt.add_entry(Descriptor::kernel_data_segment());
        let user_code = gdt.add_entry(Descriptor::user_code_segment());
        let user_data = gdt.add_entry(Descriptor::user_data_segment());
        let tss = gdt.add_entry(Descriptor::tss_segment(TSS.as_ref().unwrap()));

        GDT = Some((
            gdt,
            Selectors {
                code,
                data,
                user_code,
                user_data,
                tss,
            },
        ));

        let (ref gdt, ref sel) = GDT.as_ref().unwrap();

        gdt.load();

        // اینجا Trait Segment لازم بود
        x86_64::instructions::segmentation::CS::set_reg(sel.code);
        x86_64::instructions::segmentation::DS::set_reg(sel.data);
        x86_64::instructions::segmentation::SS::set_reg(sel.data);
        x86_64::instructions::tables::load_tss(sel.tss);
    }
}

pub fn selectors() -> &'static Selectors {
    unsafe {
        GDT.as_ref()
            .map(|(_, sel)| sel)
            .expect("GDT not initialized")
    }
}

pub fn set_privilege_stack(stack_top: VirtAddr) {
    unsafe {
        if let Some(ref mut tss) = TSS {
            tss.privilege_stack_table[0] = stack_top;
        }
    }
}
