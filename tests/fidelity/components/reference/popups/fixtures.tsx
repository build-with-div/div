// Popup reference fixtures, temporary (branch components/popups-reference-tmp).
//
// Each popup of the components track at rest (closed) and open, built from
// the vendored shadcn/ui files. The runner workflow renders them with React
// in Chrome, saves the DOM as static pages and drops the scripts; see
// build-popups.mjs. Popups that Floating UI positions are moved to the fixed
// `anchor` given here (the wrapper's top-left, CSS px), which the Div side
// uses too. Command and Combobox are missing: cmdk is not in the lockfile.

import * as React from "react"

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "../shadcn/ui/alert-dialog"
import { Button } from "../shadcn/ui/button"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuTrigger,
} from "../shadcn/ui/context-menu"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "../shadcn/ui/dialog"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from "../shadcn/ui/dropdown-menu"
import { HoverCard, HoverCardContent, HoverCardTrigger } from "../shadcn/ui/hover-card"
import {
  Menubar,
  MenubarContent,
  MenubarItem,
  MenubarMenu,
  MenubarSeparator,
  MenubarShortcut,
  MenubarTrigger,
} from "../shadcn/ui/menubar"
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from "../shadcn/ui/popover"
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from "../shadcn/ui/select"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "../shadcn/ui/sheet"
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "../shadcn/ui/tooltip"

export type PopupFixture = {
  id: string
  component: string
  description: string
  // The Floating UI wrapper's top-left, in CSS px, when open.
  anchor?: [number, number]
  // A secondary click at this viewport point opens the fixture.
  contextMenuAt?: [number, number]
  render: (open: boolean) => React.ReactElement
}

const dialog = (open: boolean) => dialogWith({ open })

// `open` controls it (the static pages); without, it is uncontrolled (the traces).
const dialogWith = (root: { open?: boolean }) => (
  <Dialog {...root}>
    <DialogTrigger asChild>
      <Button variant="outline">Edit Profile</Button>
    </DialogTrigger>
    <DialogContent>
      <DialogHeader>
        <DialogTitle>Edit profile</DialogTitle>
        <DialogDescription>Make changes to your profile here.</DialogDescription>
      </DialogHeader>
      <DialogFooter>
        <DialogClose asChild>
          <Button variant="outline">Cancel</Button>
        </DialogClose>
        <Button>Save changes</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
)

const alertDialog = (open: boolean) => (
  <AlertDialog open={open}>
    <AlertDialogTrigger asChild>
      <Button variant="outline">Show Dialog</Button>
    </AlertDialogTrigger>
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>Are you absolutely sure?</AlertDialogTitle>
        <AlertDialogDescription>This action cannot be undone.</AlertDialogDescription>
      </AlertDialogHeader>
      <AlertDialogFooter>
        <AlertDialogCancel>Cancel</AlertDialogCancel>
        <AlertDialogAction>Continue</AlertDialogAction>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
)

const sheet = (open: boolean) => (
  <Sheet open={open}>
    <SheetTrigger asChild>
      <Button variant="outline">Open</Button>
    </SheetTrigger>
    <SheetContent>
      <SheetHeader>
        <SheetTitle>Edit profile</SheetTitle>
        <SheetDescription>Make changes to your profile here.</SheetDescription>
      </SheetHeader>
      <SheetFooter>
        <Button>Save changes</Button>
      </SheetFooter>
    </SheetContent>
  </Sheet>
)

const popover = (open: boolean) => (
  <Popover open={open}>
    <PopoverTrigger asChild>
      <Button variant="outline">Open popover</Button>
    </PopoverTrigger>
    <PopoverContent align="start">
      <PopoverHeader>
        <PopoverTitle>Dimensions</PopoverTitle>
        <PopoverDescription>Set the dimensions for the layer.</PopoverDescription>
      </PopoverHeader>
    </PopoverContent>
  </Popover>
)

const hoverCard = (open: boolean) => (
  <HoverCard open={open}>
    <HoverCardTrigger asChild>
      <Button variant="link">@nextjs</Button>
    </HoverCardTrigger>
    <HoverCardContent align="start">
      <div className="space-y-1">
        <h4 className="text-sm font-semibold">@nextjs</h4>
        <p className="text-sm">The React Framework.</p>
      </div>
    </HoverCardContent>
  </HoverCard>
)

const dropdownMenu = (open: boolean) => (
  <DropdownMenu open={open} modal={false}>
    <DropdownMenuTrigger asChild>
      <Button variant="outline">Open</Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start">
      <DropdownMenuLabel>My Account</DropdownMenuLabel>
      <DropdownMenuItem>
        Profile
        <DropdownMenuShortcut>⇧⌘P</DropdownMenuShortcut>
      </DropdownMenuItem>
      <DropdownMenuItem>Billing</DropdownMenuItem>
      <DropdownMenuSeparator />
      <DropdownMenuCheckboxItem checked>Status Bar</DropdownMenuCheckboxItem>
      <DropdownMenuItem variant="destructive">Log out</DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>
)

const contextMenu = () => (
  <ContextMenu modal={false}>
    <ContextMenuTrigger className="flex h-[150px] w-[300px] items-center justify-center rounded-md border border-dashed text-sm">
      Right click here
    </ContextMenuTrigger>
    <ContextMenuContent>
      <ContextMenuItem>
        Back
        <ContextMenuShortcut>⌘[</ContextMenuShortcut>
      </ContextMenuItem>
      <ContextMenuItem disabled>Forward</ContextMenuItem>
      <ContextMenuSeparator />
      <ContextMenuItem>Reload</ContextMenuItem>
    </ContextMenuContent>
  </ContextMenu>
)

const menubar = (open: boolean) => (
  <Menubar value={open ? "file" : ""}>
    <MenubarMenu value="file">
      <MenubarTrigger>File</MenubarTrigger>
      <MenubarContent>
        <MenubarItem>
          New Tab <MenubarShortcut>⌘T</MenubarShortcut>
        </MenubarItem>
        <MenubarItem>New Window</MenubarItem>
        <MenubarSeparator />
        <MenubarItem>Print</MenubarItem>
      </MenubarContent>
    </MenubarMenu>
    <MenubarMenu value="edit">
      <MenubarTrigger>Edit</MenubarTrigger>
    </MenubarMenu>
  </Menubar>
)

const select = (open: boolean) => (
  <Select open={open}>
    <SelectTrigger className="w-[180px]">
      <SelectValue placeholder="Select a fruit" />
    </SelectTrigger>
    <SelectContent position="popper" align="start">
      <SelectGroup>
        <SelectLabel>Fruits</SelectLabel>
        <SelectItem value="apple">Apple</SelectItem>
        <SelectItem value="banana">Banana</SelectItem>
        <SelectItem value="grapes" disabled>
          Grapes
        </SelectItem>
      </SelectGroup>
    </SelectContent>
  </Select>
)

const tooltip = (open: boolean) => (
  <TooltipProvider>
    <Tooltip open={open}>
      <TooltipTrigger asChild>
        <span className="flex h-9 w-[120px] items-center text-sm">Hover</span>
      </TooltipTrigger>
      <TooltipContent side="bottom">
        <p className="w-[96px]">Add to library</p>
      </TooltipContent>
    </Tooltip>
  </TooltipProvider>
)

const both = (
  id: string,
  description: string,
  render: (open: boolean) => React.ReactElement,
  anchor?: [number, number]
): PopupFixture[] => [
  { id: `${id}-closed`, component: id, description: `${description}, closed`, render },
  { id: `${id}-open`, component: id, description: `${description}, open`, render, anchor },
]

export const popupFixtures: PopupFixture[] = [
  ...both("dialog", "Dialog with a header and a footer", dialog),
  ...both("alert-dialog", "Alert dialog with cancel and continue", alertDialog),
  ...both("sheet", "Sheet from the right with a header and a footer", sheet),
  ...both("popover", "Popover with a header, aligned to the start", popover, [16, 56]),
  ...both("hover-card", "Hover card, aligned to the start", hoverCard, [16, 56]),
  ...both("dropdown-menu", "Dropdown menu, aligned to the start", dropdownMenu, [16, 56]),
  ...both("menubar", "Menubar with the File menu", menubar, [17, 56]),
  ...both("select", "Select, popper position, aligned to the start", select, [16, 52]),
  // Trigger 120px and content 96px + px-3: centred equals aligned to the start.
  ...both("tooltip", "Tooltip below a 120px trigger, as wide as it", tooltip, [16, 57]),
  {
    id: "context-menu-closed",
    component: "context-menu",
    description: "Context menu area, closed",
    render: contextMenu,
  },
  {
    id: "context-menu-open",
    component: "context-menu",
    description: "Context menu opened by a secondary click at (100, 60)",
    anchor: [102, 60],
    contextMenuAt: [100, 60],
    render: contextMenu,
  },
]

// The fixtures of popup-traces.json, as interactive pages: uncontrolled, closed.
export const traceFixtures: { id: string; render: () => React.ReactElement }[] = [
  { id: "popup-dialog", render: () => dialogWith({}) },
]
