<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { LogOutIcon } from '@lucide/vue';

import { Button, type ButtonVariants } from '@/shared/components/ui/button';
import { useCsrfToken } from '@/shared/composables/useCsrfToken';

withDefaults(defineProps<{ variant?: ButtonVariants['variant'] }>(), { variant: 'outline' });

const token = useCsrfToken();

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
