<script setup lang="ts">
import { Badge } from '@/shared/components/ui/badge';
import { classHints, classLabels } from '../schemas/labels';
import type { Classification } from '../types';

/** How sensitive a field or a report is. The hint is what the class means, for those who do not know. */
defineProps<{ value: Classification }>();

const variants = { internal: 'secondary', confidential: 'outline', sensitive: 'destructive' } as const;
</script>

<template>
    <Badge :variant="variants[value]" :title="classHints[value]" :data-class="value">
        {{ classLabels[value] }}
    </Badge>
</template>
