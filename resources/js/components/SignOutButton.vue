<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { LogOutIcon } from '@lucide/vue';
import { onMounted, ref } from 'vue';

import { Button, type ButtonVariants } from '@/components/ui/button';

withDefaults(defineProps<{ variant?: ButtonVariants['variant'] }>(), { variant: 'outline' });

// The token changes only when someone signs in or out, and both load the whole page again.
const token = ref('');
onMounted(() => {
    token.value = document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '';
});

// Throws away the key of the encrypted history, so the back button cannot show these pages again.
function forgetHistory() {
    router.clearHistory();
}
</script>

<template>
    <!-- A plain form, not an Inertia visit: signing out ends at the SSO platform, on another site. -->
    <form method="post" action="/auth/sso-sas/logout" @submit="forgetHistory">
        <input type="hidden" name="_token" :value="token" />
        <Button type="submit" :variant="variant" size="sm">
            <LogOutIcon aria-hidden="true" />
            Keluar
        </Button>
    </form>
</template>
