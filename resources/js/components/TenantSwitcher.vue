<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { Building2Icon, ChevronsUpDownIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

const page = usePage();
const auth = computed(() => page.props.auth);

// The active tenant carries no id, but the platform's name and slug are kept in step with it.
const active = computed(() => {
    const tenant = auth.value.tenant;

    return auth.value.tenants.find(
        (choice) => tenant !== null && choice.name === tenant.name && choice.slug === tenant.slug,
    )?.id;
});

function choose(tenant: unknown) {
    if (typeof tenant !== 'string' || tenant === active.value) {
        return;
    }

    router.post('/workspace', { tenant });
}
</script>

<template>
    <DropdownMenu v-if="auth.tenant && auth.tenants.length > 1">
        <DropdownMenuTrigger as-child>
            <Button variant="ghost" size="sm" class="max-w-64">
                <Building2Icon aria-hidden="true" class="text-muted-foreground" />
                <span class="sr-only">Organisasi:</span>
                <span class="truncate">{{ auth.tenant.name }}</span>
                <ChevronsUpDownIcon aria-hidden="true" class="text-muted-foreground" />
            </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent class="w-64">
            <DropdownMenuLabel>Ganti organisasi</DropdownMenuLabel>
            <DropdownMenuSeparator />
            <DropdownMenuRadioGroup :model-value="active" @update:model-value="choose">
                <DropdownMenuRadioItem v-for="choice in auth.tenants" :key="choice.id" :value="choice.id">
                    <span class="truncate">{{ choice.name }}</span>
                </DropdownMenuRadioItem>
            </DropdownMenuRadioGroup>
        </DropdownMenuContent>
    </DropdownMenu>
    <span v-else-if="auth.tenant" class="inline-flex min-w-0 items-center gap-2 px-2.5 text-sm font-medium">
        <Building2Icon aria-hidden="true" class="size-4 shrink-0 text-muted-foreground" />
        <span class="sr-only">Organisasi:</span>
        <span class="truncate">{{ auth.tenant.name }}</span>
    </span>
</template>
