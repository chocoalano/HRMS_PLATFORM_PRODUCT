<script setup lang="ts">
import { Button } from '@/shared/components/ui/button';
import { Head, usePage } from '@inertiajs/vue3';
import { ArrowRightIcon, Building2Icon } from '@lucide/vue';

import SignOutButton from '@/shared/components/layout/SignOutButton.vue';
import StandaloneLayout from '@/shared/components/layout/StandaloneLayout.vue';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import type { TenantChoice } from '@/shared/types';

defineProps<{
    tenants: TenantChoice[];
}>();

const page = usePage();
const { choose, choosing } = useWorkspace();
</script>

<template>
    <Head :title="`Pilih organisasi · ${page.props.appName}`" />

    <StandaloneLayout
        title="Pilih organisasi"
        :subtitle="
            page.props.auth.user
                ? `Masuk sebagai ${page.props.auth.user.name} (${page.props.auth.user.email}).`
                : undefined
        "
    >
        <ul v-if="tenants.length > 0" class="flex flex-col gap-2" aria-label="Organisasi">
            <li v-for="tenant in tenants" :key="tenant.id">
                <Button
                    type="button"
                    variant="outline"
                    class="group h-auto w-full justify-start gap-3 px-3 py-2.5 text-left font-normal whitespace-normal"
                    :disabled="choosing !== null"
                    :aria-busy="choosing === tenant.id"
                    @click="choose(tenant.id)"
                >
                    <span class="flex size-9 shrink-0 items-center justify-center rounded-lg border bg-muted">
                        <Building2Icon aria-hidden="true" class="size-4" />
                    </span>
                    <span class="flex min-w-0 flex-1 flex-col">
                        <span class="truncate font-medium">{{ tenant.name }}</span>
                        <span v-if="tenant.slug" class="truncate text-xs text-muted-foreground">{{ tenant.slug }}</span>
                    </span>
                    <ArrowRightIcon
                        aria-hidden="true"
                        class="size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                    />
                </Button>
            </li>
        </ul>
        <div v-else class="rounded-lg border border-dashed px-4 py-8 text-center text-sm">
            <p class="font-medium">Anda belum memiliki akses ke organisasi mana pun.</p>
            <p class="mt-1 text-muted-foreground">
                Minta administrator organisasi Anda membuka akses aplikasi ini untuk Anda.
            </p>
        </div>
        <p v-if="page.props.errors.tenant" class="mt-3 text-sm text-destructive" role="alert">
            {{ page.props.errors.tenant }}
        </p>

        <template #footer>
            <SignOutButton variant="ghost" />
        </template>
    </StandaloneLayout>
</template>
