//! The memory nodes of a computer with more than one processor. Reading is
//! bound by how fast a processor reaches the memory that holds the model, and
//! every processor has memory of its own: engines spread over the nodes read
//! about twice as much on two processors as engines left on one of them.

/// The logical processors beside one bank of memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    mask: usize,
}

impl Node {
    /// Every node, or none where there is nothing to choose: a single node, or
    /// more processors than fit in one group, which are left to Windows.
    #[cfg(windows)]
    pub fn all() -> Vec<Self> {
        use windows::Win32::System::SystemInformation::GROUP_AFFINITY;
        use windows::Win32::System::Threading::{
            GetActiveProcessorGroupCount, GetNumaHighestNodeNumber, GetNumaNodeProcessorMaskEx,
        };
        let mut highest = 0;
        // SAFETY: both calls only write to the value they are given.
        if unsafe { GetActiveProcessorGroupCount() } != 1 || unsafe { GetNumaHighestNodeNumber(&mut highest) }.is_err() {
            return Vec::new();
        }
        let node = |number: u32| {
            let mut found = GROUP_AFFINITY::default();
            // SAFETY: as above.
            let known = unsafe { GetNumaNodeProcessorMaskEx(number as u16, &mut found) }.as_bool();
            // A node without processors holds memory only.
            (known && found.Mask != 0).then_some(Self { mask: found.Mask })
        };
        let nodes: Vec<Self> = (0..=highest).filter_map(node).collect();
        if nodes.len() > 1 { nodes } else { Vec::new() }
    }

    #[cfg(not(windows))]
    pub fn all() -> Vec<Self> {
        Vec::new()
    }

    /// Keep the calling thread on this node. Memory it is the first to use is
    /// then taken from here. A refusal leaves the thread where Windows put it.
    pub fn hold(&self) {
        #[cfg(windows)]
        {
            use windows::Win32::System::SystemInformation::GROUP_AFFINITY;
            use windows::Win32::System::Threading::{GetCurrentThread, SetThreadGroupAffinity};
            let here = GROUP_AFFINITY { Mask: self.mask, ..Default::default() };
            // SAFETY: the handle is the calling thread's own and `here` outlives the call.
            let _ = unsafe { SetThreadGroupAffinity(GetCurrentThread(), &here, None) };
        }
    }

    /// The processors as ONNX Runtime numbers them, from 1.
    pub fn processors(&self) -> String {
        let numbers = (0..usize::BITS).filter(|bit| self.mask >> bit & 1 == 1).map(|bit| (bit + 1).to_string());
        numbers.collect::<Vec<_>>().join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_are_counted_from_one() {
        assert_eq!(Node { mask: 0b1011 }.processors(), "1,2,4");
        assert_eq!(Node { mask: 1 << 28 | 1 << 55 }.processors(), "29,56");
    }

    #[test]
    fn a_single_node_is_no_choice() {
        let nodes = Node::all();
        assert_ne!(nodes.len(), 1);
        // No two nodes share a processor.
        assert_eq!(nodes.iter().map(|n| n.mask.count_ones()).sum::<u32>(), nodes.iter().fold(0, |all, n| all | n.mask).count_ones());
    }
}
