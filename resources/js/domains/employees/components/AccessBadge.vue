<script setup lang="ts">
import { BanIcon, CircleCheckIcon, CircleDashedIcon, CircleXIcon, MailIcon, RefreshCwIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { accessLabels } from '../schemas/labels';
import type { AccessState } from '../types';

defineProps<{ state: AccessState }>();

const tones = {
    none: { icon: CircleDashedIcon, color: 'text-muted-foreground' },
    invited: { icon: MailIcon, color: 'text-muted-foreground' },
    active: { icon: CircleCheckIcon, color: 'text-emerald-600 dark:text-emerald-500' },
    failed: { icon: CircleXIcon, color: 'text-destructive' },
    revoking: { icon: RefreshCwIcon, color: 'text-amber-600 dark:text-amber-500' },
    revoked: { icon: BanIcon, color: 'text-muted-foreground' },
    revoke_failed: { icon: CircleXIcon, color: 'text-destructive' },
};
</script>

<template>
    <Badge variant="outline" class="bg-background text-muted-foreground">
        <component :is="tones[state].icon" aria-hidden="true" :class="tones[state].color" />
        {{ accessLabels[state] }}
    </Badge>
</template>
