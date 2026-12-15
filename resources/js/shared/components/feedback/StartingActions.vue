<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

import { sharedRoutes } from '@/shared/api/routes';
import { Button } from '@/shared/components/ui/button';

/** What someone who cannot use a page yet may do about it; the steps are on the dashboard. */
defineProps<{ action?: { label: string; href: string } | null }>();
</script>

<template>
    <div class="flex flex-wrap gap-2">
        <Button v-if="action" as-child size="sm">
            <Link :href="action.href">{{ action.label }}</Link>
        </Button>
        <Button as-child size="sm" variant="outline">
            <Link :href="sharedRoutes.dashboard">Lihat langkah memulai</Link>
        </Button>
    </div>
</template>
