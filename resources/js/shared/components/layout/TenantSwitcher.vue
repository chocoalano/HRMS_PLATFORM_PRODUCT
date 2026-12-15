<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { ChevronsUpDownIcon } from '@lucide/vue';
import { computed } from 'vue';

import AppTile from '@/shared/components/layout/AppTile.vue';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/shared/components/ui/dropdown-menu';
import { SidebarMenu, SidebarMenuButton, SidebarMenuItem } from '@/shared/components/ui/sidebar';
import { useWorkspace } from '@/shared/composables/useWorkspace';

const page = usePage();
const { tenant: current, tenants, choose: chooseWorkspace } = useWorkspace();

// The active tenant carries no id, but the platform's name and slug are kept in step with it.
const active = computed(() => {
    const tenant = current.value;

    return tenants.value.find((choice) => tenant !== null && choice.name === tenant.name && choice.slug === tenant.slug)
        ?.id;
});

function choose(tenant: unknown) {
    if (typeof tenant !== 'string' || tenant === active.value) {
        return;
    }

    chooseWorkspace(tenant);
}
</script>

<template>
    <SidebarMenu v-if="current">
        <SidebarMenuItem>
            <DropdownMenu v-if="tenants.length > 1">
                <DropdownMenuTrigger as-child>
                    <SidebarMenuButton size="lg">
                        <AppTile />
                        <span class="grid min-w-0 flex-1 text-left leading-tight">
                            <span class="sr-only">Ganti organisasi:</span>
                            <span class="truncate font-semibold">{{ current.name }}</span>
                            <span class="truncate text-xs">{{ page.props.appName }}</span>
                        </span>
                        <ChevronsUpDownIcon aria-hidden="true" class="ml-auto" />
                    </SidebarMenuButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" class="w-64">
                    <DropdownMenuLabel>Ganti organisasi</DropdownMenuLabel>
                    <DropdownMenuSeparator />
                    <DropdownMenuRadioGroup :model-value="active" @update:model-value="choose">
                        <DropdownMenuRadioItem v-for="choice in tenants" :key="choice.id" :value="choice.id">
                            <span class="truncate">{{ choice.name }}</span>
                        </DropdownMenuRadioItem>
                    </DropdownMenuRadioGroup>
                </DropdownMenuContent>
            </DropdownMenu>

            <SidebarMenuButton v-else as="div" size="lg" class="hover:bg-transparent active:bg-transparent">
                <AppTile />
                <span class="grid min-w-0 flex-1 text-left leading-tight">
                    <span class="sr-only">Organisasi:</span>
                    <span class="truncate font-semibold">{{ current.name }}</span>
                    <span class="truncate text-xs">{{ page.props.appName }}</span>
                </span>
            </SidebarMenuButton>
        </SidebarMenuItem>
    </SidebarMenu>
</template>
