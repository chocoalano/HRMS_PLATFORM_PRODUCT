<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { LogInIcon } from '@lucide/vue';

import { sharedRoutes } from '@/shared/api/routes';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import StandaloneLayout from '@/shared/components/layout/StandaloneLayout.vue';

/** Why the last sign-in did not go through, already in words for the person. */
defineProps<{ sign_in_error: string | null }>();

const page = usePage();
</script>

<template>
    <StandaloneLayout title="Masuk" :subtitle="`Gunakan akun perusahaan Anda untuk membuka ${page.props.appName}.`">
        <div class="flex flex-col gap-5">
            <Notice v-if="sign_in_error" tone="danger" title="Belum bisa masuk">{{ sign_in_error }}</Notice>
            <!-- Signing in leaves for the SSO platform, so this is a full page load and not an Inertia visit. -->
            <Button as-child size="lg" class="w-full">
                <a :href="sharedRoutes.login">
                    <LogInIcon aria-hidden="true" />
                    Masuk dengan SSO
                </a>
            </Button>
        </div>
    </StandaloneLayout>
</template>
