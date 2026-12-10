<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { CircleAlertIcon, LogInIcon } from '@lucide/vue';

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';

/** Why the last sign-in did not go through, already in words for the person. */
defineProps<{ sign_in_error: string | null }>();

const page = usePage();
</script>

<template>
    <main class="flex min-h-svh items-center justify-center bg-muted/40 px-6">
        <div class="flex w-full max-w-md flex-col items-center gap-6 text-center">
            <div class="flex flex-col gap-2">
                <h1 class="text-3xl font-semibold tracking-tight">{{ page.props.appName }}</h1>
                <p class="text-muted-foreground">
                    Kelola data karyawan, impor dan ekspor, serta hak akses setiap orang di organisasi Anda.
                </p>
            </div>
            <Alert v-if="sign_in_error" variant="destructive" role="alert">
                <CircleAlertIcon aria-hidden="true" />
                <AlertTitle>Belum bisa masuk</AlertTitle>
                <AlertDescription>{{ sign_in_error }}</AlertDescription>
            </Alert>
            <!-- Signing in leaves for the SSO platform, so this is a full page load and not an Inertia visit. -->
            <Button as-child size="lg">
                <a href="/login">
                    <LogInIcon aria-hidden="true" />
                    Masuk dengan SSO
                </a>
            </Button>
        </div>
    </main>
</template>
