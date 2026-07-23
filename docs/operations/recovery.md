# Recovery

Every controller-owned mutation is locked, journaled, idempotent, and inspected
against provider receipts. After interruption, recovery classifies owned,
unowned, durable, ephemeral, missing, unexpected, and ambiguous state before
offering reconcile, retry, export, restore, reset, remove, or manual action.

Ambiguous ownership blocks mutation. Repeated recovery must converge without
silently losing acknowledged workspace state. User hooks and external-system
actions have explicit retry/compensation behavior and are never assumed
idempotent.
