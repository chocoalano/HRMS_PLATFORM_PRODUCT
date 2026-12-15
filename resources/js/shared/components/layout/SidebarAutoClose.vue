<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { watch } from 'vue';

import { useSidebar } from '@/shared/components/ui/sidebar';

// The layout stays mounted from page to page, so on a phone the drawer has to be closed by hand.
const page = usePage();
const { setOpenMobile } = useSidebar();

watch(
    () => page.url,
    () => setOpenMobile(false),
);
</script>

<template></template>
