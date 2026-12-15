<script setup lang="ts">
import { Badge } from '@/shared/components/ui/badge';
import { signatureStateLabels } from '../schemas/labels';
import type { SignatureState } from '../types';

defineProps<{ state: SignatureState }>();
</script>

<template>
    <Badge :variant="state === 'declined' ? 'destructive' : state === 'signed' ? 'default' : 'secondary'">
        {{ signatureStateLabels[state] }}
    </Badge>
</template>
