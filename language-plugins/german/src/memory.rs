//! The memory of the guest. The host charges a function for its whole body at every call, and a loop at
//! every turn, also for the branches not taken. This is why rare work stands in functions of its own,
//! marked `inline(never)`, all over the package. It is also why the large
//! allocator of the standard library was half of the fuel of a text. This one is small: a block has a
//! power of two as its size, and a freed block waits in the list of its size to be used again.
use std::{
    alloc::{GlobalAlloc, Layout},
    cell::Cell,
    ptr::{self, NonNull},
};

const PAGE: usize = 64 * 1024;
/// Every block starts at a multiple of this and is at least as large.
const ALIGN: usize = 16;
const CLASSES: usize = 32;

type Block = Option<NonNull<u8>>;

pub struct Memory {
    /// The freed blocks of each size. The first bytes of a freed block say where the next one is.
    free: [Cell<Block>; CLASSES],
    /// What is left of the pages taken last: where it starts and how long it is.
    rest: Cell<Block>,
    left: Cell<usize>,
    /// More pages, one after the other.
    grow: fn(pages: usize) -> Block,
}

// SAFETY: a guest has one thread, and a test uses each `Memory` in one thread only.
unsafe impl Sync for Memory {}

/// A block of class `n` has 2^n bytes.
fn class(size: usize) -> usize {
    let bits = usize::BITS - size.max(ALIGN).saturating_sub(1).leading_zeros();
    bits as usize
}

impl Memory {
    pub const fn new(grow: fn(usize) -> Block) -> Self {
        Self {
            free: [const { Cell::new(None) }; CLASSES],
            rest: Cell::new(None),
            left: Cell::new(0),
            grow,
        }
    }

    /// A block that was never used. Apart from `alloc`, which stays small this way.
    #[cold]
    #[inline(never)]
    fn fresh(&self, class: usize) -> *mut u8 {
        let size = 1usize << class;
        let mut left = self.left.get();
        if left < size {
            let pages = (size - left).div_ceil(PAGE);
            let Some(more) = (self.grow)(pages) else {
                return ptr::null_mut();
            };
            // SAFETY: `rest` has `left` bytes, so its end is inside or just behind its pages.
            let end = self.rest.get().map(|rest| unsafe { rest.add(left) });
            if end != Some(more) {
                // The new pages do not follow the last ones: what was left of those is given up.
                self.rest.set(Some(more));
                left = 0;
            }
            left += pages * PAGE;
            if left < size {
                self.left.set(left);
                return self.fresh(class);
            }
        }
        let Some(block) = self.rest.get() else {
            return ptr::null_mut();
        };
        // SAFETY: at least `size` bytes are left from `block` on.
        self.rest.set(Some(unsafe { block.add(size) }));
        self.left.set(left - size);
        block.as_ptr()
    }
}

// SAFETY: a block is handed out once until it is freed, is at least as large as asked for, because its
// class is, and starts at a multiple of `ALIGN`: pages do, and every block is a multiple of it long.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let class = class(layout.size());
        // Nothing in the package asks for a larger alignment.
        if class >= CLASSES || layout.align() > ALIGN {
            return ptr::null_mut();
        }
        let Some(block) = self.free[class].get() else {
            return self.fresh(class);
        };
        // SAFETY: a block in the list was freed and holds the next one in its first bytes.
        self.free[class].set(unsafe { block.cast::<Block>().read() });
        block.as_ptr()
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let class = class(layout.size());
        if let Some(block) = NonNull::new(block) {
            // SAFETY: the caller gives up the block, which is large enough and aligned for this.
            unsafe { block.cast::<Block>().write(self.free[class].get()) };
            self.free[class].set(Some(block));
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if class(layout.size()) == class(size) {
            return block;
        }
        // SAFETY: the caller keeps the rules of `realloc`: `size` is not 0 and fits the alignment.
        let wanted = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        // SAFETY: `wanted` is not empty.
        let new = unsafe { self.alloc(wanted) };
        if !new.is_null() {
            // SAFETY: both blocks are different and at least as long as the shorter size.
            unsafe { ptr::copy_nonoverlapping(block, new, layout.size().min(size)) };
            // SAFETY: the caller gives up the old block with its layout.
            unsafe { self.dealloc(block, layout) };
        }
        new
    }
}

#[cfg(target_arch = "wasm32")]
mod guest {
    use super::{Block, Memory, PAGE};
    use std::ptr::NonNull;

    #[global_allocator]
    static MEMORY: Memory = Memory::new(|pages| -> Block {
        match core::arch::wasm32::memory_grow(0, pages) {
            usize::MAX => None,
            before => NonNull::new((before * PAGE) as *mut u8),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::System;

    fn pages(pages: usize) -> Block {
        let layout = Layout::from_size_align(pages * PAGE, PAGE).ok()?;
        // SAFETY: the layout is not empty. The test process gives the pages back when it ends.
        NonNull::new(unsafe { System.alloc(layout) })
    }

    #[test]
    fn blocks_never_overlap_and_keep_what_was_written() {
        let memory = Memory::new(pages);
        let mut live: Vec<(*mut u8, Layout, u8)> = Vec::new();
        let mut seed = 7u32;
        for step in 0..20_000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let random = (seed >> 8) as usize;
            let mark = (step % 251) as u8;
            // SAFETY: every block is used with the layout it was asked with, until it is freed.
            unsafe {
                if live.len() < 40 {
                    let size = 1 + random
                        % if random.is_multiple_of(50) {
                            200_000
                        } else {
                            300
                        };
                    let layout = Layout::from_size_align(size, 8).unwrap();
                    let block = memory.alloc(layout);
                    assert!(!block.is_null() && (block as usize).is_multiple_of(ALIGN));
                    block.write_bytes(mark, size);
                    live.push((block, layout, mark));
                    continue;
                }
                let (block, layout, mark) = live.swap_remove(random % live.len());
                let whole = |block: *mut u8, size: usize| {
                    std::slice::from_raw_parts(block, size)
                        .iter()
                        .all(|&byte| byte == mark)
                };
                assert!(whole(block, layout.size()));
                if random.is_multiple_of(3) {
                    let size = 1 + random % 5_000;
                    let grown = memory.realloc(block, layout, size);
                    assert!(whole(grown, size.min(layout.size())));
                    grown.write_bytes(mark, size);
                    let layout = Layout::from_size_align(size, 8).unwrap();
                    live.push((grown, layout, mark));
                } else {
                    memory.dealloc(block, layout);
                }
            }
        }
    }

    #[test]
    fn a_freed_block_is_used_again_and_no_memory_is_an_answer() {
        let memory = Memory::new(pages);
        let layout = Layout::from_size_align(100, 8).unwrap();
        // SAFETY: the block is used with one layout and not after it is freed.
        unsafe {
            let block = memory.alloc(layout);
            memory.dealloc(block, layout);
            assert_eq!(memory.alloc(layout), block);
            assert!(Memory::new(|_| None).alloc(layout).is_null());
        }
    }
}
