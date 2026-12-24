//! The rejections of a root context and of the whole VM.

use crate::abi::v0_2_1::{Callback, ContextId, ContextTable, ContextType};

impl ContextTable {
    /// Marks `root` as rejected, and reports whether the table holds it.
    ///
    /// Only the mark on a root decides a rejection, so the count of rejected
    /// roots rises only when a root changes from not rejected to rejected.
    pub(crate) fn reject(&mut self, root: ContextId) -> bool {
        match self.entries.get_mut(&root) {
            Some(entry) => {
                if entry.context_type == ContextType::Root && !entry.rejected {
                    self.rejected_root_count += 1;
                }
                entry.rejected = true;
                true
            }
            None => false,
        }
    }

    pub(crate) fn is_rejected(&self, id: ContextId) -> bool {
        self.root_of(id)
            .and_then(|root| self.entries.get(&root))
            .is_some_and(|entry| entry.rejected)
    }

    pub(crate) fn reject_vm(&mut self, root: ContextId) {
        self.vm_rejected = Some(root);
    }

    pub(crate) fn vm_rejected(&self) -> Option<ContextId> {
        self.vm_rejected
    }

    /// The callback that refused `id`, with a VM rejection outranking a root
    /// rejection.
    pub(crate) fn rejection_of(&self, id: ContextId) -> Option<Callback> {
        if self.vm_rejected.is_some() {
            return Some(Callback::VmStart);
        }
        if self.rejected_root_count == 0 {
            return None;
        }
        self.is_rejected(id).then_some(Callback::Configure)
    }
}
