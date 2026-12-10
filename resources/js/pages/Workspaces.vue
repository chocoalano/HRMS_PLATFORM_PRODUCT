<script setup lang="ts">
import { Head, router, usePage } from '@inertiajs/vue3';
import { ArrowRightIcon, Building2Icon } from '@lucide/vue';
import { ref } from 'vue';

import SignOutButton from '@/components/SignOutButton.vue';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import type { TenantChoice } from '@/types';

defineProps<{
    tenants: TenantChoice[];
}>();

const page = usePage();
const choosing = ref<string | null>(null);

function choose(tenant: TenantChoice) {
    router.post(
        '/workspace',
        { tenant: tenant.id },
        {
            onStart: () => {
                choosing.value = tenant.id;
            },
            onFinish: () => {
                choosing.value = null;
            },
        },
    );
}
</script>

<template>
    <Head :title="`Pilih organisasi · ${page.props.appName}`" />

    <main class="flex min-h-svh items-center justify-center bg-muted/40 px-4 py-10">
        <Card class="w-full max-w-md">
            <CardHeader>
                <CardTitle class="text-lg">Pilih organisasi</CardTitle>
                <CardDescription v-if="page.props.auth.user">
                    Masuk sebagai {{ page.props.auth.user.name }} ({{ page.props.auth.user.email }}).
                </CardDescription>
            </CardHeader>

            <CardContent>
                <ul v-if="tenants.length > 0" class="flex flex-col gap-2" aria-label="Organisasi">
                    <li v-for="tenant in tenants" :key="tenant.id">
                        <button
                            type="button"
                            class="group flex w-full items-center gap-3 rounded-lg border bg-background px-3 py-2.5 text-left transition-colors outline-none hover:bg-muted focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"
                            :disabled="choosing !== null"
                            :aria-busy="choosing === tenant.id"
                            @click="choose(tenant)"
                        >
                            <Building2Icon aria-hidden="true" class="size-4 shrink-0 text-muted-foreground" />
                            <span class="flex min-w-0 flex-1 flex-col">
                                <span class="truncate font-medium">{{ tenant.name }}</span>
                                <span v-if="tenant.slug" class="truncate text-xs text-muted-foreground">
                                    {{ tenant.slug }}
                                </span>
                            </span>
                            <ArrowRightIcon
                                aria-hidden="true"
                                class="size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                            />
                        </button>
                    </li>
                </ul>
                <div v-else class="rounded-lg border border-dashed px-4 py-8 text-center">
                    <p class="font-medium">Anda belum memiliki akses ke organisasi mana pun.</p>
                    <p class="mt-1 text-muted-foreground">
                        Minta administrator organisasi Anda membuka akses aplikasi ini untuk Anda.
                    </p>
                </div>
                <p v-if="page.props.errors.tenant" class="mt-3 text-sm text-destructive" role="alert">
                    {{ page.props.errors.tenant }}
                </p>
            </CardContent>

            <CardFooter class="justify-end">
                <SignOutButton variant="ghost" />
            </CardFooter>
        </Card>
    </main>
</template>
