<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { LogInIcon } from '@lucide/vue';

import { Button } from '@/components/ui/button';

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
